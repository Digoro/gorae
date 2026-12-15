//! HKCU 레지스트리 문자열 값 읽기/쓰기/삭제. 자동 시작(Run 키)과 사용자 환경 변수(Environment 키)가 함께 쓴다.

use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_EXPAND_SZ, REG_SZ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey,
    RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};

/// 값 종류. `Expand`는 `%VAR%`를 펼쳐 쓰는 값(PATH 등).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Expand,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 값과 종류. 없거나 문자열이 아니면 None. `%VAR%`는 펼치지 않고 원문 그대로 돌려준다.
pub fn get(subkey: &str, name: &str) -> Option<(String, Kind)> {
    let (k, v) = (wide(subkey), wide(name));
    let mut buf = vec![0u16; 16 * 1024];
    let mut len = (buf.len() * 2) as u32;
    let mut ty = 0u32;
    // SAFETY: 키/값 이름은 NUL로 끝나고, buf와 len은 바이트 단위 크기를 정확히 전달한다.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            v.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
            &mut ty,
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return None;
    }
    let n = (len as usize / 2).saturating_sub(1);
    let kind = if ty == REG_EXPAND_SZ { Kind::Expand } else { Kind::Plain };
    Some((String::from_utf16_lossy(&buf[..n]), kind))
}

/// `value`가 Some이면 쓰고, None이면 값을 지운다(없어도 오류 아님).
pub fn set(subkey: &str, name: &str, value: Option<(&str, Kind)>) -> Result<(), String> {
    let k = wide(subkey);
    let mut hkey: HKEY = std::ptr::null_mut();
    // SAFETY: 경로는 NUL로 끝나고, 성공하면 아래에서 반드시 닫는다.
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) };
    if rc != 0 {
        return Err(format!("레지스트리 키를 열지 못했습니다: {subkey} (코드 {rc})"));
    }
    let n = wide(name);
    let rc = match value {
        Some((text, kind)) => {
            let data = wide(text);
            let ty = if kind == Kind::Expand { REG_EXPAND_SZ } else { REG_SZ };
            // SAFETY: data는 NUL로 끝나는 UTF-16이고 바이트 길이를 정확히 전달한다.
            unsafe { RegSetValueExW(hkey, n.as_ptr(), 0, ty, data.as_ptr().cast(), (data.len() * 2) as u32) }
        }
        // SAFETY: 열린 키와 NUL로 끝나는 값 이름.
        None => match unsafe { RegDeleteValueW(hkey, n.as_ptr()) } {
            2 => 0, // ERROR_FILE_NOT_FOUND: 이미 없음
            rc => rc,
        },
    };
    // SAFETY: 위에서 연 키를 한 번만 닫는다.
    unsafe { RegCloseKey(hkey) };
    if rc == 0 { Ok(()) } else { Err(format!("레지스트리 값을 쓰지 못했습니다: {name} (코드 {rc})")) }
}
