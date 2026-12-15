//! Windows 로그인 때 자동 실행: HKCU\Software\Microsoft\Windows\CurrentVersion\Run.
//!
//! 값은 `"<gorae.exe 경로>" --background` 이고, `--background`로 시작하면 창 없이 트레이로만 뜬다.
//! 관리자 권한이 필요 없는 사용자 단위 등록이다.

use crate::registry::{self, Kind};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// 실제 앱이 쓰는 Run 값 이름
pub const VALUE_NAME: &str = "Gorae";
pub const BACKGROUND_ARG: &str = "--background";

/// Run 키에 넣을 명령줄.
pub fn command_line(exe: &std::path::Path) -> String {
    format!("\"{}\" {BACKGROUND_ARG}", exe.display())
}

/// 등록되어 있으면 그 명령줄.
pub fn registered_in(name: &str) -> Option<String> {
    registry::get(RUN_KEY, name).map(|(v, _)| v)
}

pub fn set_in(name: &str, command: Option<&str>) -> Result<(), String> {
    registry::set(RUN_KEY, name, command.map(|c| (c, Kind::Plain)))
}

pub fn is_enabled() -> bool {
    registered_in(VALUE_NAME).is_some()
}

pub fn set_enabled(on: bool) -> Result<(), String> {
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        set_in(VALUE_NAME, Some(&command_line(&exe)))
    } else {
        set_in(VALUE_NAME, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_path_and_adds_background() {
        let c = command_line(std::path::Path::new(r"C:\Program Files\Gorae\gorae.exe"));
        assert_eq!(c, r#""C:\Program Files\Gorae\gorae.exe" --background"#);
    }

    /// 실제 레지스트리에 쓰되, 앱이 쓰는 이름이 아닌 임시 이름으로 하고 끝나면 지운다.
    #[test]
    fn registry_roundtrip_with_temp_name() {
        let name = format!("GoraeTest-{}", std::process::id());
        assert_eq!(registered_in(&name), None);
        set_in(&name, Some(r#""C:\고래\gorae.exe" --background"#)).unwrap();
        assert_eq!(registered_in(&name).as_deref(), Some(r#""C:\고래\gorae.exe" --background"#));
        set_in(&name, None).unwrap();
        assert_eq!(registered_in(&name), None);
        set_in(&name, None).unwrap(); // 없는 값을 지워도 오류가 아니다
    }
}
