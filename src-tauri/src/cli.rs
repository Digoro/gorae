//! 설치기가 쓰는 명령줄. 창 없이 일을 하고 끝낸다(결과는 종료 코드와 로그).
//!
//! - `--setup [--data-dir <폴더>] [--autostart] [--integrate]`: 설치 직후 설정을 적용한다. 주지 않은 항목은 바꾸지 않는다.
//!   `--data-dir`은 배포판이 아직 없을 때만 적용한다(업그레이드로 데이터를 옮기지 않는다).
//! - `--uninstall-cleanup [--remove-data]`: 제거 전 정리. 자동 시작과 Docker 연동을 되돌리고, `--remove-data`면 엔진 배포판(이미지·컨테이너·볼륨)도 지운다.
//! - `--quit`: 실행 중인 Gorae에게 엔진을 정상 종료하고 끝내라고 알린다(설치기의 업그레이드·제거 전에 쓴다). 실행 중이 아니면 아무것도 하지 않는다.

use std::path::PathBuf;

use crate::autostart;
use crate::config::{self, Config};
use crate::engine::{self, wsl};
use crate::integration::{self, Env};

pub const QUIT_ARG: &str = "--quit";
/// 첫 번째 인스턴스가 쥐고 있는 이름 있는 뮤텍스(설치기가 "실행 중인가"를 확인하는 데 쓴다).
pub const APP_MUTEX: &str = "Gorae-AppMutex";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Setup { data_dir: Option<PathBuf>, autostart: bool, integrate: bool },
    UninstallCleanup { remove_data: bool },
    Quit,
}

/// 명령줄(프로그램 이름 제외)을 해석한다. 설치기 명령이 아니면 `Ok(None)`(일반 실행).
pub fn parse(args: &[String]) -> Result<Option<Command>, String> {
    let has = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| -> Result<Option<String>, String> {
        match args.iter().position(|a| a == name) {
            None => Ok(None),
            Some(i) => args.get(i + 1).filter(|v| !v.starts_with("--")).cloned().map(Some).ok_or_else(|| format!("{name} 뒤에 값이 필요합니다")),
        }
    };
    if has("--setup") {
        return Ok(Some(Command::Setup { data_dir: value("--data-dir")?.map(PathBuf::from), autostart: has("--autostart"), integrate: has("--integrate") }));
    }
    if has("--uninstall-cleanup") {
        return Ok(Some(Command::UninstallCleanup { remove_data: has("--remove-data") }));
    }
    if has(QUIT_ARG) {
        return Ok(Some(Command::Quit));
    }
    Ok(None)
}

/// 이름 있는 뮤텍스를 만들어 끝까지 쥔다. 다른 인스턴스가 이미 쥐고 있으면 true.
pub fn hold_app_mutex() -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = APP_MUTEX.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: name은 NUL로 끝나는 UTF-16. 핸들은 프로세스가 끝날 때까지 일부러 닫지 않는다(그동안 뮤텍스가 유지된다).
    let already = unsafe {
        CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        GetLastError() == ERROR_ALREADY_EXISTS
    };
    already
}

/// 설치기 명령을 실행한다. `Quit`는 여기서 처리하지 않는다(main이 단일 인스턴스 전달로 처리).
pub fn run(cmd: &Command) -> Result<(), String> {
    match cmd {
        Command::Setup { data_dir, autostart, integrate } => setup(data_dir.as_deref(), *autostart, *integrate),
        Command::UninstallCleanup { remove_data } => uninstall_cleanup(*remove_data),
        Command::Quit => Ok(()),
    }
}

fn block_on<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio 런타임").block_on(f)
}

fn setup(data_dir: Option<&std::path::Path>, autostart_on: bool, integrate: bool) -> Result<(), String> {
    let path = config::paths::config_file();
    let mut cfg = Config::load(&path)?;
    let mut errors = Vec::new();

    if let Some(dir) = data_dir {
        // 배포판이 이미 있으면(업그레이드·재설치) 데이터는 그대로 둔다.
        if wsl::registered_base_path().is_none() {
            engine::validate_new_data_dir(&cfg.data_dir(), dir, 0, None).map_err(|e| e.to_string())?;
            cfg.data_dir = Some(dir.to_path_buf());
        } else {
            tracing::info!("배포판이 이미 있어 데이터 위치는 바꾸지 않습니다");
        }
    }
    if autostart_on {
        match autostart::set_enabled(true) {
            Ok(()) => cfg.autostart = true,
            Err(e) => errors.push(e),
        }
    }
    cfg.save(&path)?;

    if integrate {
        // 연동은 실패해도 설치를 막지 않는다(설정에서 다시 켤 수 있다). 성공하면 켜 둔 것으로 기억한다.
        match integration::enable(&Env::system(), cfg.engine_port) {
            Ok(()) => {
                cfg.docker_integration = true;
                cfg.save(&path)?;
            }
            Err(e) => errors.push(e),
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

fn uninstall_cleanup(remove_data: bool) -> Result<(), String> {
    let mut errors = Vec::new();
    if let Err(e) = autostart::set_enabled(false) {
        errors.push(e);
    }
    let env = Env::system();
    if config::paths::integration_state().exists() || integration::status(&env, 0).context {
        if let Err(e) = integration::disable(&env) {
            errors.push(e);
        }
    }
    if remove_data {
        if let Err(e) = block_on(async {
            wsl::terminate().await?;
            wsl::unregister().await
        }) {
            errors.push(e.to_string());
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn normal_launch_is_not_a_command() {
        assert_eq!(parse(&a(&[])).unwrap(), None);
        assert_eq!(parse(&a(&["--background"])).unwrap(), None);
    }

    #[test]
    fn parses_setup_with_korean_path_and_flags() {
        let c = parse(&a(&["--setup", "--data-dir", r"D:\고래 데이터\wsl", "--autostart", "--integrate"])).unwrap().unwrap();
        assert_eq!(c, Command::Setup { data_dir: Some(PathBuf::from(r"D:\고래 데이터\wsl")), autostart: true, integrate: true });
        let c = parse(&a(&["--setup"])).unwrap().unwrap();
        assert_eq!(c, Command::Setup { data_dir: None, autostart: false, integrate: false });
    }

    #[test]
    fn data_dir_needs_a_value() {
        assert!(parse(&a(&["--setup", "--data-dir"])).is_err());
        assert!(parse(&a(&["--setup", "--data-dir", "--autostart"])).is_err());
    }

    #[test]
    fn parses_cleanup_and_quit() {
        assert_eq!(parse(&a(&["--uninstall-cleanup"])).unwrap(), Some(Command::UninstallCleanup { remove_data: false }));
        assert_eq!(parse(&a(&["--uninstall-cleanup", "--remove-data"])).unwrap(), Some(Command::UninstallCleanup { remove_data: true }));
        assert_eq!(parse(&a(&["--quit"])).unwrap(), Some(Command::Quit));
    }
}
