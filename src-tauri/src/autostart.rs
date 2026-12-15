//! Windows 로그인 때 자동 실행: HKCU\Software\Microsoft\Windows\CurrentVersion\Run.
//!
//! 값은 `"<gorae.exe 경로>" --background` 이고, `--background`로 시작하면 창 없이 트레이로만 뜬다.
//! 관리자 권한이 필요 없는 사용자 단위 등록이다.

use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// 실제 앱이 쓰는 Run 값 이름
pub const VALUE_NAME: &str = "Gorae";
pub const BACKGROUND_ARG: &str = "--background";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Run 키에 넣을 명령줄.
pub fn command_line(exe: &std::path::Path) -> String {
    format!("\"{}\" {BACKGROUND_ARG}", exe.display())
}

/// 등록되어 있으면 그 명령줄.
pub fn registered_in(name: &str) -> Option<String> {
    let (k, v) = (wide(RUN_KEY), wide(name));
    let mut buf = vec![0u16; 2048];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: 키/값 이름은 NUL로 끝나고, buf와 len은 바이트 단위 크기를 정확히 전달한다.
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
    if rc != 0 {
        return None;
    }
    let n = (len as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..n]))
}

pub fn set_in(name: &str, command: Option<&str>) -> Result<(), String> {
    let k = wide(RUN_KEY);
    let mut hkey: HKEY = std::ptr::null_mut();
    // SAFETY: 경로는 NUL로 끝나고, 성공하면 아래에서 반드시 닫는다.
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) };
    if rc != 0 {
        return Err(format!("Run 키를 열지 못했습니다 (코드 {rc})"));
    }
    let n = wide(name);
    let rc = match command {
        Some(cmd) => {
            let data = wide(cmd);
            // SAFETY: data는 NUL로 끝나는 UTF-16이고 바이트 길이를 정확히 전달한다.
            unsafe { RegSetValueExW(hkey, n.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32) }
        }
        // SAFETY: 열린 키와 NUL로 끝나는 값 이름.
        None => match unsafe { RegDeleteValueW(hkey, n.as_ptr()) } {
            2 => 0, // ERROR_FILE_NOT_FOUND: 이미 없음
            rc => rc,
        },
    };
    // SAFETY: 위에서 연 키를 한 번만 닫는다.
    unsafe { RegCloseKey(hkey) };
    if rc == 0 { Ok(()) } else { Err(format!("자동 시작 설정을 쓰지 못했습니다 (코드 {rc})")) }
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
