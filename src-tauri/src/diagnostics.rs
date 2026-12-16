//! 진단 정보: 문제가 생겼을 때 한 번에 복사해서 보낼 수 있는 텍스트를 만든다.
//!
//! 이 모듈은 순수 함수(개인정보 가리기, 로그 끝부분 읽기)와 몇 가지 시스템 조회만 한다.
//! 엔진 상태·설정 같은 앱 상태는 `app.rs`의 명령이 모아서 `assemble`에 넘긴다.

use std::path::Path;

use tokio::process::Command;

/// 로그 한 덩어리의 최대 크기. 너무 길면 붙여 넣기 어렵다.
const MAX_SECTION_BYTES: usize = 12 * 1024;

/// 개인정보를 가린다.
/// - 프록시 주소의 `user:password@` → `***@`
/// - Windows 사용자 이름(3자 이상일 때) → `<user>` (경로에 들어 있는 이름까지 모두)
pub fn sanitize(text: &str, user_name: &str) -> String {
    let mut out = mask_url_credentials(text);
    let user = user_name.trim();
    if user.chars().count() >= 3 {
        out = replace_ignore_case(&out, user, "<user>");
    }
    out
}

fn mask_url_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("://") {
        let (head, tail) = rest.split_at(i + 3);
        out.push_str(head);
        // 권한 부분(다음 '/', 공백, 따옴표 전까지)에 '@'가 있으면 그 앞이 자격 증명이다.
        let end = tail.find(|c: char| c == '/' || c.is_whitespace() || c == '"' || c == '\'').unwrap_or(tail.len());
        match tail[..end].rfind('@') {
            Some(at) => {
                out.push_str("***");
                rest = &tail[at..];
            }
            None => rest = tail,
        }
    }
    out.push_str(rest);
    out
}

fn replace_ignore_case(text: &str, needle: &str, with: &str) -> String {
    let (lt, ln) = (text.to_lowercase(), needle.to_lowercase());
    // 소문자 변환으로 바이트 길이가 달라지는 글자가 있으면 위치가 어긋나므로 그대로 둔다.
    if lt.len() != text.len() || ln.len() != needle.len() {
        return text.replace(needle, with);
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    while let Some(p) = lt[last..].find(&ln) {
        let start = last + p;
        out.push_str(&text[last..start]);
        out.push_str(with);
        last = start + needle.len();
    }
    out.push_str(&text[last..]);
    out
}

/// 파일의 마지막 `max_lines`줄(최대 12 KB). 읽을 수 없으면 사유를 문장으로 돌려준다.
pub fn tail_of_file(path: &Path, max_lines: usize) -> String {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return format!("(읽을 수 없음: {} — {e})", path.display()),
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(max_lines);
    let mut s = lines[from..].join("\n");
    if s.len() > MAX_SECTION_BYTES {
        let mut cut = s.len() - MAX_SECTION_BYTES;
        while !s.is_char_boundary(cut) {
            cut += 1;
        }
        s = format!("…{}", &s[cut..]);
    }
    s
}

/// 날짜별 `gorae.log.YYYY-MM-DD` 중 가장 최근 것.
pub fn latest_gorae_log(dir: &Path) -> Option<std::path::PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("gorae.log")))
        .collect();
    files.sort();
    files.pop()
}

/// 구역 제목과 본문을 이어 붙인다.
pub fn assemble(sections: &[(&str, String)]) -> String {
    let mut out = String::new();
    for (title, body) in sections {
        out.push_str(&format!("## {title}\n{}\n\n", body.trim_end()));
    }
    out
}

/// Windows 버전. `cmd /c ver`의 한 줄(예: `Microsoft Windows [Version 10.0.19045.5555]`).
pub async fn windows_version() -> String {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    match Command::new("cmd").args(["/C", "ver"]).creation_flags(CREATE_NO_WINDOW).kill_on_drop(true).output().await {
        Ok(o) => String::from_utf8_lossy(&o.stdout).lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("(알 수 없음)").to_string(),
        Err(e) => format!("(조회 실패: {e})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_proxy_credentials() {
        assert_eq!(sanitize("http://kim:p%40ss@proxy.corp:8080", ""), "http://***@proxy.corp:8080");
        assert_eq!(sanitize("HTTPS_PROXY=https://u:p@a.b:1 NO_PROXY=x", ""), "HTTPS_PROXY=https://***@a.b:1 NO_PROXY=x");
        assert_eq!(sanitize("http://proxy.corp:8080/path@x", ""), "http://proxy.corp:8080/path@x", "경로의 @는 자격 증명이 아니다");
        assert_eq!(sanitize("no urls here", ""), "no urls here");
    }

    #[test]
    fn masks_user_name_everywhere_ignoring_case() {
        let t = r"C:\Users\홍길동\AppData and /mnt/c/users/홍길동/x";
        assert_eq!(sanitize(t, "홍길동"), r"C:\Users\<user>\AppData and /mnt/c/users/<user>/x");
        assert_eq!(sanitize(r"D:\Docs\Alice\a ALICE", "alice"), r"D:\Docs\<user>\a <user>");
    }

    #[test]
    fn short_user_names_are_left_alone() {
        assert_eq!(sanitize("ab cd", "ab"), "ab cd");
    }

    #[test]
    fn tail_keeps_last_lines() {
        let dir = std::env::temp_dir().join(format!("gorae-diag-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.log");
        std::fs::write(&f, (1..=10).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n")).unwrap();
        assert_eq!(tail_of_file(&f, 3), "line 8\nline 9\nline 10");
        assert!(tail_of_file(&dir.join("none.log"), 3).contains("읽을 수 없음"));
        std::fs::write(dir.join("gorae.log.2026-12-01"), "x").unwrap();
        std::fs::write(dir.join("gorae.log.2026-12-16"), "y").unwrap();
        assert!(latest_gorae_log(&dir).unwrap().ends_with("gorae.log.2026-12-16"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn assemble_formats_sections() {
        let s = assemble(&[("가", "본문\n".to_string()), ("나", "x".to_string())]);
        assert_eq!(s, "## 가\n본문\n\n## 나\nx\n\n");
    }
}
