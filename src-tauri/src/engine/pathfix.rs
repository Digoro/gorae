//! Windows 경로 → 배포판(WSL) 경로 자동 변환.
//!
//! dockerd는 Linux라서 `docker run -v C:\Users\me\dir:/data`의 `C:`의 콜론을 구분자로 읽고 실패한다.
//! Docker Desktop은 중간에서 요청을 고쳐 주는데, Gorae는 Windows 쪽 중계(relay.rs)가 이미 있으므로 같은 자리에서 한다.
//!
//! 클라이언트 → 엔진 방향의 HTTP 요청을 순서대로 읽다가 `POST /containers/create`의 본문에서
//! `HostConfig.Binds[]`와 `HostConfig.Mounts[]`(type=bind)의 Windows 경로만 `/mnt/<드라이브>/…`로 바꾼다.
//! 다른 요청은 바이트 그대로 흘리고, 해석할 수 없는 연결(청크 본문, Upgrade/hijack, 너무 큰 헤더 등)은
//! 그 연결의 나머지를 변환 없이 통과시킨다(변환 기능이 없을 때와 같은 동작).

use std::io;
use std::path::Path;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::network::windows_to_wsl_path;

/// 헤더가 이보다 길면 HTTP로 보지 않고 통과시킨다.
const MAX_HEAD: usize = 64 * 1024;
/// create 요청 본문은 보통 수 KB다. 이보다 크면 고치지 않고 통과시킨다.
const MAX_BODY: usize = 1024 * 1024;

/// Windows 경로 하나를 배포판 경로로. 변환할 필요가 없거나 할 수 없으면 None.
///
/// - `C:\a b\한글`, `C:/a/b` → `/mnt/c/a b/한글`, `/mnt/c/a/b`
/// - `\\wsl$\<배포판>\home\me`, `\\wsl.localhost\<배포판>\home\me` → `/home/me`
/// - 그 밖의 UNC(`\\server\share`)는 변환하지 않는다(dockerd 오류가 그대로 나간다).
pub fn to_wsl_path(p: &str) -> Option<String> {
    let lower = p.to_ascii_lowercase();
    for prefix in [r"\\wsl$\", r"\\wsl.localhost\", "//wsl$/", "//wsl.localhost/"] {
        if lower.starts_with(prefix) {
            let rest = &p[prefix.len()..];
            // 배포판 이름 다음부터가 배포판 안 경로
            let after_distro = rest.find(['\\', '/']).map_or("", |i| &rest[i..]);
            let path = after_distro.replace('\\', "/");
            return Some(if path.is_empty() { "/".to_string() } else { path });
        }
    }
    let b = p.as_bytes();
    // 드라이브 문자 + ':' + 구분자여야 한다(`C:foo`는 아니다). Docker는 볼륨 이름을 두 글자 이상으로 제한하므로
    // 한 글자 + ':' 형태는 볼륨 이름이 아니라 드라이브 경로다.
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        return windows_to_wsl_path(Path::new(p));
    }
    None
}

/// `HostConfig.Binds`의 한 항목(`원본:대상[:옵션]`)에서 원본이 Windows 경로면 바꾼다.
pub fn convert_bind(spec: &str) -> Option<String> {
    let b = spec.as_bytes();
    let start = if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        2
    } else if spec.starts_with(r"\\") || spec.starts_with("//") {
        2
    } else {
        return None;
    };
    // 원본 경로는 다음 ':' 앞까지(Windows 경로에는 ':'가 들어갈 수 없다)
    let colon = start + spec[start..].find(':')?;
    let (src, rest) = spec.split_at(colon);
    Some(format!("{}{}", to_wsl_path(src)?, rest))
}

/// `containers/create` 본문의 Windows 경로를 고친다. 바꿀 것이 없거나 JSON이 아니면 None.
pub fn convert_create_body(body: &[u8]) -> Option<Vec<u8>> {
    let mut v: Value = serde_json::from_slice(body).ok()?;
    let host = v.get_mut("HostConfig")?;
    let mut changed = false;
    if let Some(binds) = host.get_mut("Binds").and_then(Value::as_array_mut) {
        for item in binds.iter_mut() {
            let Some(spec) = item.as_str() else { continue };
            if let Some(new) = convert_bind(spec) {
                tracing::debug!(from = spec, to = %new, "Windows 경로 바인드를 변환");
                *item = Value::String(new);
                changed = true;
            }
        }
    }
    if let Some(mounts) = host.get_mut("Mounts").and_then(Value::as_array_mut) {
        for m in mounts.iter_mut() {
            if m.get("Type").and_then(Value::as_str) != Some("bind") {
                continue;
            }
            let Some(src) = m.get("Source").and_then(Value::as_str) else { continue };
            if let Some(new) = to_wsl_path(src) {
                tracing::debug!(from = src, to = %new, "Windows 경로 마운트를 변환");
                m["Source"] = Value::String(new);
                changed = true;
            }
        }
    }
    if changed { serde_json::to_vec(&v).ok() } else { None }
}

struct Head {
    method: String,
    path: String,
    content_length: Option<usize>,
    /// 청크 본문, Upgrade, Expect 등 이 필터가 따라갈 수 없는 요청
    opaque: bool,
}

fn parse_head(head: &str) -> Head {
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").split('?').next().unwrap_or("").to_string();
    let (mut content_length, mut opaque) = (None, false);
    for line in lines {
        let Some((k, v)) = line.split_once(':') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        match k.as_str() {
            "content-length" => content_length = v.parse::<usize>().ok().or_else(|| {
                opaque = true;
                None
            }),
            "transfer-encoding" if v.to_ascii_lowercase().contains("chunked") => opaque = true,
            "upgrade" | "expect" => opaque = true,
            "connection" if v.to_ascii_lowercase().contains("upgrade") => opaque = true,
            _ => {}
        }
    }
    Head { method, path, content_length, opaque }
}

/// `/containers/create` 또는 `/v1.43/containers/create`
fn is_create(method: &str, path: &str) -> bool {
    if method != "POST" {
        return false;
    }
    let rest = match path.strip_prefix("/v") {
        Some(r) => r.split_once('/').map(|(ver, tail)| (ver, tail)),
        None => None,
    };
    match rest {
        Some((ver, tail)) => ver.chars().all(|c| c.is_ascii_digit() || c == '.') && tail == "containers/create",
        None => path == "/containers/create",
    }
}

fn find_head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

/// 헤더의 `Content-Length` 값을 바꾼 새 헤더 바이트.
fn with_content_length(head: &str, len: usize) -> Vec<u8> {
    head.split("\r\n")
        .map(|l| match l.split_once(':') {
            Some((k, _)) if k.trim().eq_ignore_ascii_case("content-length") => format!("{k}: {len}"),
            _ => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\r\n")
        .into_bytes()
}

/// 남은 바이트를 변환 없이 끝까지 흘린다.
async fn passthrough<R, W>(rd: &mut R, w: &mut W, pending: &[u8], mut total: u64) -> io::Result<u64>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    w.write_all(pending).await?;
    total += pending.len() as u64;
    Ok(total + tokio::io::copy(rd, w).await?)
}

/// 클라이언트 → 엔진 방향을 복사하면서 create 요청의 Windows 경로를 고친다. 반환값은 보낸 바이트 수.
pub async fn forward_requests<R, W>(rd: &mut R, w: &mut W) -> io::Result<u64>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut total = 0u64;
    let mut buf: Vec<u8> = Vec::with_capacity(8 * 1024);
    let mut tmp = vec![0u8; 16 * 1024];
    loop {
        // 헤더가 다 올 때까지 읽는다.
        let head_end = loop {
            if let Some(p) = find_head_end(&buf) {
                break p;
            }
            if buf.len() > MAX_HEAD {
                return passthrough(rd, w, &buf, total).await;
            }
            let n = rd.read(&mut tmp).await?;
            if n == 0 {
                w.write_all(&buf).await?;
                return Ok(total + buf.len() as u64);
            }
            buf.extend_from_slice(&tmp[..n]);
        };
        let Ok(head_text) = std::str::from_utf8(&buf[..head_end]) else {
            return passthrough(rd, w, &buf, total).await;
        };
        let head = parse_head(head_text);
        if head.opaque {
            return passthrough(rd, w, &buf, total).await;
        }
        let body_len = head.content_length.unwrap_or(0);

        if is_create(&head.method, &head.path) && body_len > 0 && body_len <= MAX_BODY {
            // 본문을 다 모은 뒤 고쳐서 보낸다.
            while buf.len() < head_end + body_len {
                let n = rd.read(&mut tmp).await?;
                if n == 0 {
                    w.write_all(&buf).await?;
                    return Ok(total + buf.len() as u64);
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            let body = &buf[head_end..head_end + body_len];
            let out_len = match convert_create_body(body) {
                Some(new_body) => {
                    let mut out = with_content_length(&buf_head(&buf, head_end), new_body.len());
                    out.extend_from_slice(b"\r\n\r\n");
                    out.extend_from_slice(&new_body);
                    w.write_all(&out).await?;
                    out.len()
                }
                None => {
                    w.write_all(&buf[..head_end + body_len]).await?;
                    head_end + body_len
                }
            };
            total += out_len as u64;
            buf.drain(..head_end + body_len);
            continue;
        }

        // 그 밖의 요청: 헤더와 `Content-Length`만큼의 본문을 그대로 보낸다.
        let have = (buf.len() - head_end).min(body_len);
        w.write_all(&buf[..head_end + have]).await?;
        total += (head_end + have) as u64;
        buf.drain(..head_end + have);
        let mut left = body_len - have;
        while left > 0 {
            let want = left.min(tmp.len());
            let n = rd.read(&mut tmp[..want]).await?;
            if n == 0 {
                return Ok(total);
            }
            w.write_all(&tmp[..n]).await?;
            total += n as u64;
            left -= n;
        }
    }
}

/// 마지막 빈 줄(`\r\n\r\n`)을 뺀 헤더 문자열.
fn buf_head(buf: &[u8], head_end: usize) -> String {
    String::from_utf8_lossy(&buf[..head_end - 4]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_drive_paths() {
        assert_eq!(to_wsl_path(r"C:\Users\me\dir").as_deref(), Some("/mnt/c/Users/me/dir"));
        assert_eq!(to_wsl_path("D:/dev/oms/data").as_deref(), Some("/mnt/d/dev/oms/data"));
        assert_eq!(to_wsl_path(r"c:\a b\한글 폴더").as_deref(), Some("/mnt/c/a b/한글 폴더"));
        assert_eq!(to_wsl_path(r"\\?\C:\x").as_deref(), None, "확장 접두사는 드라이브 형태로 시작하지 않으므로 그대로 둔다");
    }

    #[test]
    fn converts_wsl_unc_paths() {
        assert_eq!(to_wsl_path(r"\\wsl$\gorae\home\me").as_deref(), Some("/home/me"));
        assert_eq!(to_wsl_path(r"\\wsl.localhost\gorae\data").as_deref(), Some("/data"));
        assert_eq!(to_wsl_path(r"\\WSL$\gorae").as_deref(), Some("/"));
        assert_eq!(to_wsl_path(r"\\server\share\x"), None);
    }

    #[test]
    fn leaves_other_paths_alone() {
        assert_eq!(to_wsl_path("/mnt/c/x"), None);
        assert_eq!(to_wsl_path("myvolume"), None);
        assert_eq!(to_wsl_path("ab:/data"), None, "두 글자 이상 이름은 볼륨 이름");
        assert_eq!(to_wsl_path("C:foo"), None);
    }

    #[test]
    fn converts_bind_specs() {
        assert_eq!(convert_bind(r"C:\Users\me\dir:/data").as_deref(), Some("/mnt/c/Users/me/dir:/data"));
        assert_eq!(convert_bind(r"C:\Users\me\dir:/data:ro").as_deref(), Some("/mnt/c/Users/me/dir:/data:ro"));
        assert_eq!(convert_bind(r"D:\DEV\oms\data\postgres:/var/lib/postgresql/data:rw").as_deref(), Some("/mnt/d/DEV/oms/data/postgres:/var/lib/postgresql/data:rw"));
        assert_eq!(convert_bind("C:/a b/한글:/d").as_deref(), Some("/mnt/c/a b/한글:/d"));
        assert_eq!(convert_bind(r"\\wsl$\gorae\home\me:/h").as_deref(), Some("/home/me:/h"));
        // 바꾸지 않는 것
        assert_eq!(convert_bind("/mnt/c/x:/data"), None);
        assert_eq!(convert_bind("pgdata:/var/lib/postgresql/data"), None);
        assert_eq!(convert_bind("vol:/data"), None);
        assert_eq!(convert_bind("v:data:/d"), None, "드라이브 문자 뒤에 구분자가 없으면 경로가 아니다");
        assert_eq!(convert_bind(r"C:\only-source"), None, "대상이 없는 항목은 그대로 둔다");
        assert_eq!(convert_bind(r"\\server\share\x:/d"), None);
    }

    #[test]
    fn rewrites_create_body() {
        let body = br#"{"Image":"alpine","HostConfig":{"Binds":["C:\\Users\\me\\a:/a","vol:/b"],"Mounts":[{"Type":"bind","Source":"D:\\x y","Target":"/x"},{"Type":"volume","Source":"C:\\not-a-path","Target":"/y"}]}}"#;
        let out = convert_create_body(body).expect("changed");
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["HostConfig"]["Binds"][0], "/mnt/c/Users/me/a:/a");
        assert_eq!(v["HostConfig"]["Binds"][1], "vol:/b");
        assert_eq!(v["HostConfig"]["Mounts"][0]["Source"], "/mnt/d/x y");
        assert_eq!(v["HostConfig"]["Mounts"][1]["Source"], r"C:\not-a-path", "volume 타입은 건드리지 않는다");
        assert_eq!(v["Image"], "alpine");
    }

    #[test]
    fn keeps_body_when_nothing_to_change() {
        assert!(convert_create_body(br#"{"Image":"a","HostConfig":{"Binds":["v:/d","/mnt/c/x:/y"]}}"#).is_none());
        assert!(convert_create_body(br#"{"Image":"a"}"#).is_none());
        assert!(convert_create_body(b"not json").is_none());
    }

    #[test]
    fn detects_create_requests() {
        assert!(is_create("POST", "/containers/create"));
        assert!(is_create("POST", "/v1.43/containers/create"));
        assert!(is_create("POST", "/v1.52/containers/create"));
        assert!(!is_create("GET", "/containers/create"));
        assert!(!is_create("POST", "/containers/abc/start"));
        assert!(!is_create("POST", "/v1.43/containers/create/x"));
        assert!(!is_create("POST", "/volumes/create"));
    }

    fn create_request(body: &str, extra: &str) -> Vec<u8> {
        format!(
            "POST /v1.43/containers/create?name=t HTTP/1.1\r\nHost: docker\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    async fn run(input: &[u8]) -> Vec<u8> {
        let mut rd = input;
        let mut out = Vec::new();
        forward_requests(&mut rd, &mut out).await.unwrap();
        out
    }

    fn split(out: &[u8]) -> (String, Vec<u8>) {
        let p = find_head_end(out).unwrap();
        (String::from_utf8(out[..p].to_vec()).unwrap(), out[p..].to_vec())
    }

    #[tokio::test]
    async fn create_request_is_rewritten_and_length_fixed() {
        let req = create_request(r#"{"HostConfig":{"Binds":["C:\\Users\\me\\a:/a"]}}"#, "");
        let out = run(&req).await;
        let (head, body) = split(&out);
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["HostConfig"]["Binds"][0], "/mnt/c/Users/me/a:/a");
        assert!(head.contains(&format!("Content-Length: {}", body.len())), "{head}");
        assert!(head.starts_with("POST /v1.43/containers/create?name=t HTTP/1.1\r\n"));
        assert!(head.contains("Content-Type: application/json"));
    }

    #[tokio::test]
    async fn second_request_on_same_connection_is_untouched() {
        let mut req = create_request(r#"{"HostConfig":{"Binds":["D:\\a:/a"]}}"#, "");
        let ping = b"GET /_ping HTTP/1.1\r\nHost: docker\r\n\r\n";
        req.extend_from_slice(ping);
        let post = b"POST /containers/abc/start HTTP/1.1\r\nHost: docker\r\nContent-Length: 2\r\n\r\n{}";
        req.extend_from_slice(post);
        let out = run(&req).await;
        assert!(out.ends_with(&[&ping[..], &post[..]].concat()));
        assert!(String::from_utf8_lossy(&out).contains("/mnt/d/a:/a"));
    }

    #[tokio::test]
    async fn opaque_requests_pass_through_unchanged() {
        // 청크 본문
        let chunked = b"POST /v1.43/containers/create HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n10\r\n{\"a\":\"C:\\\\x:/d\"}\r\n0\r\n\r\n".to_vec();
        assert_eq!(run(&chunked).await, chunked);
        // Upgrade(attach 등) 뒤의 바이트는 해석하지 않는다.
        let upgrade = b"POST /containers/abc/attach HTTP/1.1\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n\r\nraw bytes C:\\x:/d".to_vec();
        assert_eq!(run(&upgrade).await, upgrade);
    }

    #[tokio::test]
    async fn bad_json_and_oversized_bodies_pass_through() {
        let bad = create_request("{not json C:\\x:/d", "");
        assert_eq!(run(&bad).await, bad);
        let none = create_request(r#"{"HostConfig":{"Binds":["vol:/d"]}}"#, "");
        assert_eq!(run(&none).await, none);
    }

    #[tokio::test]
    async fn non_create_post_with_body_is_forwarded_exactly() {
        let body = "x".repeat(100_000);
        let req = format!("POST /build HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}", body.len()).into_bytes();
        assert_eq!(run(&req).await, req);
    }

    #[tokio::test]
    async fn works_when_request_arrives_in_tiny_pieces() {
        let req = create_request(r#"{"HostConfig":{"Binds":["C:\\한글 폴더\\a:/a"]}}"#, "");
        let (mut tx, mut rx) = tokio::io::duplex(7);
        let r = req.clone();
        tokio::spawn(async move {
            for c in r.chunks(5) {
                tx.write_all(c).await.unwrap();
            }
        });
        let mut out = Vec::new();
        forward_requests(&mut rx, &mut out).await.unwrap();
        let (head, body) = split(&out);
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["HostConfig"]["Binds"][0], "/mnt/c/한글 폴더/a:/a");
        assert!(head.contains(&format!("Content-Length: {}", body.len())));
    }

    #[tokio::test]
    async fn truncated_input_is_forwarded_as_is() {
        let req = b"POST /containers/create HTTP/1.1\r\nContent-Length: 50\r\n\r\n{\"short\"".to_vec();
        assert_eq!(run(&req).await, req);
    }
}
