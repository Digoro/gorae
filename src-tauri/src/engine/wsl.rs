//! wsl.exe 호출. 모든 호출은 콘솔 창이 뜨지 않도록 CREATE_NO_WINDOW로 실행한다.

use std::ffi::{OsStr, OsString};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use super::decode::{decode_wsl_output, parse_distro_list};
use super::error::{EngineError, ErrorKind, classify_wsl_error};

/// Gorae 전용 배포판 이름.
pub const DISTRO: &str = "gorae";

/// 콘솔 창을 만들지 않는다.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 일반 wsl.exe 호출 제한 시간. VM이 처음 뜰 때를 고려해 넉넉히 둔다.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);
/// import/move/compact처럼 디스크 작업이 큰 호출의 제한 시간.
const LONG_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// wsl.exe 경로. PATH가 바뀌어 있어도 시스템 폴더의 것을 쓴다.
pub fn wsl_exe() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| OsString::from(r"C:\Windows"));
    PathBuf::from(root).join("System32").join("wsl.exe")
}

/// CREATE_NO_WINDOW와 `WSL_UTF8=1`을 적용한 wsl.exe 명령을 만든다.
/// `WSL_UTF8`을 지원하지 않는 WSL은 UTF-16으로 출력하지만 디코더가 둘 다 처리한다.
pub fn command<I, S>(args: I) -> Command
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut cmd = Command::new(wsl_exe());
    cmd.args(args)
        .env("WSL_UTF8", "1")
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .kill_on_drop(true);
    cmd
}

/// 배포판 안에서 root로 실행하는 인자: `-d gorae -u root --exec <prog> <args...>`.
/// `--exec`는 셸을 거치지 않으므로 실행 파일은 절대 경로로 준다(`/sbin`은 PATH에서 찾지 못함).
pub fn exec_args<I, S>(program: &str, args: I) -> Vec<OsString>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    debug_assert!(program.starts_with('/'), "--exec 실행 파일은 절대 경로여야 한다");
    let mut v: Vec<OsString> = ["-d", DISTRO, "-u", "root", "--exec", program].iter().map(OsString::from).collect();
    v.extend(args.into_iter().map(|a| a.as_ref().to_owned()));
    v
}

pub fn import_args(install_dir: &Path, rootfs: &Path) -> Vec<OsString> {
    vec![
        "--import".into(),
        DISTRO.into(),
        install_dir.as_os_str().to_owned(),
        rootfs.as_os_str().to_owned(),
        "--version".into(),
        "2".into(),
    ]
}

pub fn move_args(new_dir: &Path) -> Vec<OsString> {
    vec!["--manage".into(), DISTRO.into(), "--move".into(), new_dir.as_os_str().to_owned()]
}

pub fn compact_args() -> Vec<OsString> {
    ["--manage", DISTRO, "--compact"].iter().map(OsString::from).collect()
}

#[derive(Debug, Clone)]
pub struct WslOutput {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl WslOutput {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }

    /// stdout과 stderr를 합친 진단 메시지. (wsl.exe 자체 오류는 stdout으로 나온다)
    pub fn message(&self) -> String {
        let mut s = self.stdout.trim().to_owned();
        if !self.stderr.trim().is_empty() {
            if !s.is_empty() {
                s.push('\n');
            }
            s.push_str(self.stderr.trim());
        }
        s
    }

    /// 실패를 EngineError로 바꾼다. 오류 코드로 원인을 분류하고, 모르면 `fallback`을 쓴다.
    pub fn to_error(&self, fallback: ErrorKind) -> EngineError {
        let msg = self.message();
        let kind = classify_wsl_error(&msg).unwrap_or(fallback);
        let detail = if msg.is_empty() { format!("wsl.exe 종료 코드 {:?}", self.code) } else { msg };
        EngineError::new(kind, detail)
    }
}

/// wsl.exe를 실행하고 끝날 때까지 기다린다.
pub async fn run<I, S>(args: I, timeout: Duration) -> Result<WslOutput, EngineError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let args: Vec<OsString> = args.into_iter().map(|a| a.as_ref().to_owned()).collect();
    tracing::debug!(?args, "wsl.exe 실행");
    let child = command(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| spawn_error(&e))?;
    let out = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| EngineError::new(ErrorKind::Other, format!("wsl.exe가 {}초 안에 끝나지 않았습니다: {args:?}", timeout.as_secs())))?
        .map_err(|e| EngineError::new(ErrorKind::Other, format!("wsl.exe 실행 실패: {e}")))?;
    let result = WslOutput {
        code: out.status.code(),
        stdout: decode_wsl_output(&out.stdout),
        stderr: decode_wsl_output(&out.stderr),
    };
    tracing::debug!(code = ?result.code, msg = %result.message(), "wsl.exe 종료");
    Ok(result)
}

/// 배포판의 eth0 IPv4 주소. Windows에서 `<주소>:<포트>`로 컨테이너 게시 포트에 직접 접속할 수 있다.
/// WSL을 다시 시작하면 바뀔 수 있으므로 오래 들고 있지 않는다.
pub async fn distro_ip() -> Result<Ipv4Addr, EngineError> {
    let out = run(exec_args("/sbin/ip", ["-4", "-o", "addr", "show", "eth0"]), Duration::from_secs(15)).await?;
    if !out.success() {
        return Err(out.to_error(ErrorKind::Other));
    }
    parse_ipv4(&out.stdout).ok_or_else(|| EngineError::new(ErrorKind::Other, format!("배포판 IP를 찾지 못했습니다: {}", out.stdout.trim())))
}

/// `ip -4 -o addr show eth0` 출력에서 첫 주소를 꺼낸다: `2: eth0    inet 172.22.28.175/20 brd ...`
pub fn parse_ipv4(s: &str) -> Option<Ipv4Addr> {
    let rest = &s[s.find("inet ")? + 5..];
    rest.split(['/', ' ']).next()?.parse().ok()
}

/// wsl.exe 자체를 실행하지 못한 경우. 파일이 없으면 WSL 미설치로 본다.
pub fn spawn_error(e: &std::io::Error) -> EngineError {
    if e.kind() == std::io::ErrorKind::NotFound {
        EngineError::new(ErrorKind::WslNotInstalled, format!("{} 없음", wsl_exe().display()))
    } else {
        EngineError::new(ErrorKind::Other, format!("wsl.exe 실행 실패: {e}"))
    }
}

/// `wsl --status`로 WSL 사용 가능 여부를 확인한다.
pub async fn check_available() -> Result<(), EngineError> {
    if !wsl_exe().exists() {
        return Err(EngineError::new(ErrorKind::WslNotInstalled, format!("{} 없음", wsl_exe().display())));
    }
    let out = run(["--status"], DEFAULT_TIMEOUT).await?;
    if out.success() {
        Ok(())
    } else {
        // 분류되지 않는 --status 실패는 대부분 WSL 미설치(구형 inbox wsl.exe 안내 문구)다.
        Err(out.to_error(ErrorKind::WslNotInstalled))
    }
}

/// 설치된 배포판 이름 목록.
pub async fn list_distros() -> Result<Vec<String>, EngineError> {
    let child = command(["-l", "-q"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| spawn_error(&e))?;
    let out = tokio::time::timeout(DEFAULT_TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| EngineError::new(ErrorKind::Other, "wsl -l -q 시간 초과"))?
        .map_err(|e| EngineError::new(ErrorKind::Other, e.to_string()))?;
    if out.status.success() {
        return Ok(parse_distro_list(&out.stdout));
    }
    // 배포판이 하나도 없으면 오류 코드와 함께 실패한다. 이것은 "목록이 비었음"으로 본다.
    let msg = decode_wsl_output(&out.stdout);
    if msg.to_ascii_uppercase().contains("WSL_E_DEFAULT_DISTRO_NOT_FOUND") || msg.to_ascii_uppercase().contains("NO INSTALLED DISTRIBUTIONS") {
        return Ok(Vec::new());
    }
    let w = WslOutput { code: out.status.code(), stdout: msg, stderr: decode_wsl_output(&out.stderr) };
    Err(w.to_error(ErrorKind::Other))
}

pub async fn distro_exists() -> Result<bool, EngineError> {
    Ok(list_distros().await?.iter().any(|d| d.eq_ignore_ascii_case(DISTRO)))
}

/// 등록된 gorae 배포판의 실제 폴더(VHD 위치). WSL 등록 정보(HKCU\...\Lxss\{GUID}\BasePath)에서 읽는다.
/// 배포판이 없으면 None.
pub fn registered_base_path() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    const LXSS: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
    let read = |subkey: &str, value: &str| -> Option<String> {
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (k, v) = (wide(subkey), wide(value));
        let mut buf = vec![0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: 키/값 이름은 NUL로 끝나고, buf와 len은 바이트 단위 크기를 정확히 전달한다.
        let rc = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
        };
        if rc != 0 {
            return None;
        }
        let n = (len as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..n]))
    };
    // 하위 키(배포판 GUID)를 열거해서 이름이 gorae인 것을 찾는다.
    for guid in lxss_subkeys(LXSS) {
        let key = format!(r"{LXSS}\{guid}");
        if read(&key, "DistributionName").is_some_and(|n| n.eq_ignore_ascii_case(DISTRO)) {
            return read(&key, "BasePath").map(|p| PathBuf::from(strip_verbatim(&p)));
        }
    }
    None
}

fn lxss_subkeys(path: &str) -> Vec<String> {
    use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW};
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    // SAFETY: 경로는 NUL로 끝나고, 성공 시 hkey는 아래에서 닫는다.
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0.. {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: name 버퍼와 길이(문자 수)를 정확히 전달한다.
        let rc = unsafe {
            RegEnumKeyExW(hkey, i, name.as_mut_ptr(), &mut len, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
        };
        if rc != 0 {
            break;
        }
        out.push(String::from_utf16_lossy(&name[..len as usize]));
    }
    // SAFETY: 위에서 연 키를 한 번만 닫는다.
    unsafe { RegCloseKey(hkey) };
    out
}

/// `\\?\D:\path` → `D:\path`
pub fn strip_verbatim(p: &str) -> &str {
    p.strip_prefix(r"\\?\").unwrap_or(p)
}

/// `wsl --import gorae <install_dir> <rootfs> --version 2`
pub async fn import(install_dir: &Path, rootfs: &Path) -> Result<(), EngineError> {
    if !rootfs.is_file() {
        return Err(EngineError::new(ErrorKind::RootfsMissing, rootfs.display().to_string()));
    }
    std::fs::create_dir_all(install_dir)
        .map_err(|e| EngineError::new(ErrorKind::ImportFailed, format!("{}: {e}", install_dir.display())))?;
    let out = run(import_args(install_dir, rootfs), LONG_TIMEOUT).await?;
    if out.success() { Ok(()) } else { Err(out.to_error(ErrorKind::ImportFailed)) }
}

/// `wsl -t gorae`
pub async fn terminate() -> Result<(), EngineError> {
    let out = run(["-t", DISTRO], DEFAULT_TIMEOUT).await?;
    if out.success() || super::error::is_distro_not_found(&out.message()) {
        Ok(())
    } else {
        Err(out.to_error(ErrorKind::Other))
    }
}

/// `wsl --unregister gorae` — 배포판과 그 안의 모든 데이터를 지운다.
pub async fn unregister() -> Result<(), EngineError> {
    let out = run(["--unregister", DISTRO], LONG_TIMEOUT).await?;
    if out.success() || super::error::is_distro_not_found(&out.message()) {
        Ok(())
    } else {
        Err(out.to_error(ErrorKind::Other))
    }
}

/// `wsl --manage gorae --move <new_dir>`
pub async fn move_distro(new_dir: &Path) -> Result<(), EngineError> {
    let out = run(move_args(new_dir), LONG_TIMEOUT).await?;
    if out.success() { Ok(()) } else { Err(out.to_error(ErrorKind::Other)) }
}

/// VHD 파일을 다른 프로세스가 쥐고 있지 않을 때까지 기다린다.
///
/// 배포판을 `wsl -t`로 끝낸 직후에도 WSL VM이 VHD를 잠시(실측 20~60초, VM 유휴 종료 때까지) 쥐고 있어서
/// `--manage --move`가 `ERROR_SHARING_VIOLATION`으로 실패한다. wsl.exe를 반복 호출하면 VM의 유휴 타이머가
/// 늘어나므로, 파일을 독점으로 열어 보는 것으로 확인한다. 다른 배포판이 VM을 붙들고 있으면 시간이 지나도 풀리지 않는다.
/// (`wsl --shutdown`은 사용자의 다른 배포판까지 끄므로 쓰지 않는다.)
pub async fn wait_vhd_released(vhd: &Path, timeout: Duration) -> Result<(), EngineError> {
    use std::os::windows::fs::OpenOptionsExt;
    let deadline = std::time::Instant::now() + timeout;
    loop {
        // share_mode(0): 다른 누구도 열어 두지 않았을 때만 열린다.
        match std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(vhd) {
            Ok(_) => return Ok(()),
            // 파일이 없으면 기다릴 이유가 없다(이후 단계가 오류를 낸다).
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) if std::time::Instant::now() >= deadline => {
                return Err(EngineError::new(
                    ErrorKind::Other,
                    format!(
                        "WSL이 {}을(를) 아직 사용 중입니다 ({e}). 다른 WSL 배포판이 실행 중이면 끝낸 뒤 다시 시도하세요.",
                        vhd.display()
                    ),
                ));
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(500)).await,
        }
    }
}

/// `wsl --manage gorae --compact`
pub async fn compact() -> Result<(), EngineError> {
    let out = run(compact_args(), LONG_TIMEOUT).await?;
    if out.success() { Ok(()) } else { Err(out.to_error(ErrorKind::Other)) }
}

/// 배포판 안에서 root로 명령을 실행한다.
pub async fn exec<I, S>(program: &str, args: I) -> Result<WslOutput, EngineError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    run(exec_args(program, args), DEFAULT_TIMEOUT).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn vhd_wait_returns_when_file_is_free_or_missing() {
        let dir = std::env::temp_dir().join(format!("gorae-vhd-wait-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("ext4.vhdx");
        wait_vhd_released(&f, Duration::from_millis(100)).await.unwrap(); // 없음
        std::fs::write(&f, "x").unwrap();
        wait_vhd_released(&f, Duration::from_millis(100)).await.unwrap(); // 아무도 안 씀
        // 누군가 열어 두면 제한 시간 뒤에 실패한다.
        let held = std::fs::OpenOptions::new().read(true).open(&f).unwrap();
        let e = wait_vhd_released(&f, Duration::from_millis(600)).await.unwrap_err();
        assert!(e.to_string().contains("아직 사용 중"), "{e}");
        drop(held);
        wait_vhd_released(&f, Duration::from_millis(100)).await.unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exec_args_use_root_and_exec() {
        let a = exec_args("/usr/bin/dockerd", ["-H", "unix:///var/run/docker.sock"]);
        let a: Vec<_> = a.iter().map(|s| s.to_string_lossy().into_owned()).collect();
        assert_eq!(a, ["-d", "gorae", "-u", "root", "--exec", "/usr/bin/dockerd", "-H", "unix:///var/run/docker.sock"]);
    }

    #[test]
    fn import_args_keep_korean_paths() {
        let a = import_args(Path::new(r"C:\Users\이상훈\AppData\Local\gorae\wsl"), Path::new(r"C:\Program Files\Gorae\gorae-rootfs.tar"));
        let a: Vec<_> = a.iter().map(|s| s.to_string_lossy().into_owned()).collect();
        assert_eq!(
            a,
            ["--import", "gorae", r"C:\Users\이상훈\AppData\Local\gorae\wsl", r"C:\Program Files\Gorae\gorae-rootfs.tar", "--version", "2"]
        );
    }

    #[test]
    fn strips_verbatim_prefix() {
        assert_eq!(strip_verbatim(r"\\?\D:\dev\docker\DockerDesktopWSL\main"), r"D:\dev\docker\DockerDesktopWSL\main");
        assert_eq!(strip_verbatim(r"D:\gorae\wsl"), r"D:\gorae\wsl");
    }

    #[test]
    fn manage_args() {
        let m: Vec<_> = move_args(Path::new(r"D:\gorae\wsl")).iter().map(|s| s.to_string_lossy().into_owned()).collect();
        assert_eq!(m, ["--manage", "gorae", "--move", r"D:\gorae\wsl"]);
        let c: Vec<_> = compact_args().iter().map(|s| s.to_string_lossy().into_owned()).collect();
        assert_eq!(c, ["--manage", "gorae", "--compact"]);
    }

    #[test]
    fn output_message_and_error_classification() {
        let o = WslOutput {
            code: Some(-1),
            stdout: "오류 코드: Wsl/Service/CreateInstance/CreateVm/HCS/HCS_E_HYPERV_NOT_INSTALLED\n".into(),
            stderr: String::new(),
        };
        assert!(!o.success());
        let e = o.to_error(ErrorKind::Other);
        assert_eq!(e.kind, ErrorKind::VirtualizationDisabled);
        assert!(e.detail.contains("HCS_E_HYPERV_NOT_INSTALLED"));
    }

    #[test]
    fn parses_distro_ip() {
        let out = "2: eth0    inet 172.22.28.175/20 brd 172.22.31.255 scope global eth0\\       valid_lft forever preferred_lft forever";
        assert_eq!(parse_ipv4(out), Some(Ipv4Addr::new(172, 22, 28, 175)));
        assert_eq!(parse_ipv4(""), None);
        assert_eq!(parse_ipv4("2: eth0 link/ether"), None);
    }

    #[test]
    fn empty_failure_has_exit_code_detail() {
        let o = WslOutput { code: Some(1), stdout: String::new(), stderr: String::new() };
        assert_eq!(o.to_error(ErrorKind::ImportFailed).detail, "wsl.exe 종료 코드 Some(1)");
    }
}
