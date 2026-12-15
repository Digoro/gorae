//! 고정 드라이브 목록과 여유 공간. 데이터 위치 선택 화면(첫 실행·설정)이 쓴다.

use std::path::PathBuf;

use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

/// GetDriveTypeW의 "고정 디스크" 반환값(winbase.h DRIVE_FIXED).
const DRIVE_FIXED: u32 = 3;

use crate::engine::free_space;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    /// "C:"
    pub letter: String,
    pub free: u64,
    /// Windows가 설치된 드라이브(%LOCALAPPDATA%가 있는 곳)
    pub system: bool,
}

/// 비트 마스크(GetLogicalDrives)에서 드라이브 문자를 뽑는다.
pub fn letters_from_mask(mask: u32) -> Vec<char> {
    (0..26u32).filter(|i| mask & (1 << i) != 0).map(|i| (b'A' + i as u8) as char).collect()
}

/// 고정 디스크(USB·네트워크·CD 제외)와 여유 공간.
pub fn fixed_drives() -> Vec<Drive> {
    let system = crate::config::paths::default_data_dir().to_string_lossy().chars().next().map(|c| c.to_ascii_uppercase());
    // SAFETY: 인자가 없는 조회 함수.
    let mask = unsafe { GetLogicalDrives() };
    letters_from_mask(mask)
        .into_iter()
        .filter_map(|l| {
            let root = format!("{l}:\\");
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: wide는 NUL로 끝나는 유효한 UTF-16 경로.
            let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
            if kind != DRIVE_FIXED {
                return None;
            }
            let free = free_space(&PathBuf::from(&root))?;
            Some(Drive { letter: format!("{l}:"), free, system: Some(l) == system })
        })
        .collect()
}

/// 드라이브 안의 기본 데이터 폴더. 시스템 드라이브는 %LOCALAPPDATA%\gorae\wsl, 나머지는 `X:\gorae\wsl`.
pub fn default_path_on(d: &Drive) -> PathBuf {
    if d.system { crate::config::paths::default_data_dir() } else { PathBuf::from(format!("{}\\gorae\\wsl", d.letter)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_to_letters() {
        assert_eq!(letters_from_mask(0b101), vec!['A', 'C']);
        assert_eq!(letters_from_mask(0), Vec::<char>::new());
    }

    #[test]
    fn this_pc_has_a_system_drive() {
        let d = fixed_drives();
        assert!(d.iter().any(|x| x.system), "{d:?}");
    }
}
