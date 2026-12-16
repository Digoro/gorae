//! 엔진 헬스체크: `GET /_ping`.
//! Windows 쪽 중계 포트로 요청해서 중계 → wsl.exe → socat → dockerd 경로 전체를 확인한다.

use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// 한 번 `/_ping`을 보내고 `200 OK` + 본문 `OK`이면 true.
pub async fn ping_once(port: u16, timeout: Duration) -> bool {
    ping_diag(port, timeout).await.is_ok()
}

/// `ping_once`와 같지만 실패하면 어느 단계에서 왜 실패했는지를 돌려준다(로그와 오류 화면용).
pub async fn ping_diag(port: u16, timeout: Duration) -> Result<(), String> {
    // 0 = 연결 중, 1 = 요청 보냄(응답 기다리는 중)
    let stage = AtomicU8::new(0);
    let received = AtomicUsize::new(0);
    let attempt = async {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.map_err(|e| format!("127.0.0.1:{port} 연결 실패: {e}"))?;
        s.write_all(b"GET /_ping HTTP/1.1\r\nHost: docker\r\nConnection: close\r\n\r\n")
            .await
            .map_err(|e| format!("요청 쓰기 실패: {e}"))?;
        stage.store(1, Ordering::Relaxed);
        let mut buf = Vec::with_capacity(512);
        let mut chunk = [0u8; 512];
        loop {
            match s.read(&mut chunk).await {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    received.store(buf.len(), Ordering::Relaxed);
                    // 응답이 다 왔으면 EOF를 기다리지 않는다. 일부 환경(WSL 2.6.x 등)에서는 wsl.exe가
                    // 중계기가 끝난 뒤에도 stdout을 닫지 않아, EOF를 기다리면 정상 응답을 받고도 시간 초과가 난다(실측).
                    if response_complete(&buf) {
                        break;
                    }
                }
                Err(e) => return Err(format!("응답 읽기 실패: {e} (받은 {}바이트)", buf.len())),
            }
        }
        if is_ping_ok(&buf) {
            Ok(())
        } else {
            let head: String = String::from_utf8_lossy(&buf).chars().take(120).collect();
            Err(format!("응답이 올바르지 않음({}바이트): {:?}", buf.len(), head))
        }
    };
    match tokio::time::timeout(timeout, attempt).await {
        Ok(r) => r,
        Err(_) => Err(match stage.load(Ordering::Relaxed) {
            0 => format!("{}초 안에 연결되지 않음", timeout.as_secs()),
            _ => format!("요청을 보냈지만 {}초 안에 응답이 끝나지 않음(받은 {}바이트)", timeout.as_secs(), received.load(Ordering::Relaxed)),
        }),
    }
}

/// HTTP 응답이 헤더와 `Content-Length`만큼의 본문까지 다 왔는지. `Content-Length`가 없으면 false(EOF를 기다린다).
pub fn response_complete(buf: &[u8]) -> bool {
    let Some(head_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else { return false };
    let head = String::from_utf8_lossy(&buf[..head_end]);
    let len = head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case("content-length").then(|| v.trim().parse::<usize>().ok()).flatten()
    });
    match len {
        Some(n) => buf.len() >= head_end + 4 + n,
        None => false,
    }
}

/// `/_ping` 응답이 정상인지 판별한다.
pub fn is_ping_ok(response: &[u8]) -> bool {
    let text = String::from_utf8_lossy(response);
    let mut parts = text.splitn(2, "\r\n\r\n");
    let head = parts.next().unwrap_or("");
    let body = parts.next().unwrap_or("");
    let status_ok = head.lines().next().is_some_and(|l| l.starts_with("HTTP/1.") && l.split_whitespace().nth(1) == Some("200"));
    // 본문은 그대로 "OK"이거나 chunked 인코딩("2\r\nOK\r\n0\r\n\r\n")일 수 있다.
    status_ok && (body == "OK" || body.lines().any(|l| l.trim() == "OK"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_plain_ok() {
        let r = b"HTTP/1.1 200 OK\r\nApi-Version: 1.57\r\nContent-Length: 2\r\n\r\nOK";
        assert!(is_ping_ok(r));
    }

    #[test]
    fn accepts_chunked_ok() {
        let r = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nOK\r\n0\r\n\r\n";
        assert!(is_ping_ok(r));
    }

    #[test]
    fn rejects_errors_and_garbage() {
        assert!(!is_ping_ok(b"HTTP/1.1 500 Internal Server Error\r\n\r\nOK"));
        assert!(!is_ping_ok(b""));
        assert!(!is_ping_ok(b"HTTP/1.1 200 OK\r\n\r\nNOPE"));
    }

    #[tokio::test]
    async fn closed_port_is_false() {
        // 아무도 듣지 않는 포트. Windows는 거부에 ~2초 걸리므로 제한 시간을 짧게 준다.
        assert!(!ping_once(1, Duration::from_millis(300)).await);
    }

    async fn serve_once(reply: Option<&'static [u8]>) -> u16 {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut b = [0u8; 256];
            let _ = tokio::io::AsyncReadExt::read(&mut s, &mut b).await;
            match reply {
                Some(r) => {
                    let _ = tokio::io::AsyncWriteExt::write_all(&mut s, r).await;
                }
                None => tokio::time::sleep(Duration::from_secs(5)).await,
            }
        });
        port
    }

    #[tokio::test]
    async fn diag_says_why_it_failed() {
        let e = ping_diag(1, Duration::from_millis(300)).await.unwrap_err();
        assert!(e.contains("연결"), "{e}");

        let port = serve_once(None).await;
        let e = ping_diag(port, Duration::from_millis(300)).await.unwrap_err();
        assert!(e.contains("요청을 보냈지만"), "{e}");

        let port = serve_once(Some(b"HTTP/1.1 500 Oops\r\n\r\nno")).await;
        let e = ping_diag(port, Duration::from_secs(2)).await.unwrap_err();
        assert!(e.contains("올바르지 않음"), "{e}");

        let port = serve_once(Some(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK")).await;
        assert!(ping_diag(port, Duration::from_secs(2)).await.is_ok());
    }

    #[test]
    fn response_complete_follows_content_length() {
        assert!(!response_complete(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n"));
        assert!(!response_complete(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nO"));
        assert!(response_complete(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nOK"));
        assert!(!response_complete(b"HTTP/1.1 200 OK\r\n\r\nOK"), "길이를 모르면 EOF까지 기다린다");
    }

    #[tokio::test]
    async fn ping_succeeds_even_if_server_never_closes() {
        // 응답은 다 보내고 연결은 닫지 않는 서버(wsl.exe가 EOF를 늦게 주는 환경)를 흉내 낸다.
        let port = serve_once_open(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nServer: Docker\r\n\r\nOK").await;
        let t = std::time::Instant::now();
        assert!(ping_diag(port, Duration::from_secs(5)).await.is_ok());
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    async fn serve_once_open(reply: &'static [u8]) -> u16 {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut b = [0u8; 256];
            let _ = tokio::io::AsyncReadExt::read(&mut s, &mut b).await;
            let _ = tokio::io::AsyncWriteExt::write_all(&mut s, reply).await;
            tokio::time::sleep(Duration::from_secs(10)).await; // 닫지 않는다
        });
        port
    }
}
