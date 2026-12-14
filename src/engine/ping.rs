//! 엔진 헬스체크: `GET /_ping`.
//! Windows 쪽 중계 포트로 요청해서 중계 → wsl.exe → socat → dockerd 경로 전체를 확인한다.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// 한 번 `/_ping`을 보내고 `200 OK` + 본문 `OK`이면 true.
pub async fn ping_once(port: u16, timeout: Duration) -> bool {
    tokio::time::timeout(timeout, async {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        s.write_all(b"GET /_ping HTTP/1.1\r\nHost: docker\r\nConnection: close\r\n\r\n").await.ok()?;
        let mut buf = Vec::with_capacity(512);
        s.read_to_end(&mut buf).await.ok()?;
        Some(is_ping_ok(&buf))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or(false)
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
}
