//! 엔진 오류 종류와 사용자 안내 문구.

use std::fmt;

/// 엔진을 시작·관리하다 생긴 오류의 종류. UI가 원인과 해결 방법을 보여 주는 데 쓴다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// WSL이 설치되어 있지 않거나 "Linux용 Windows 하위 시스템" 기능이 꺼져 있다.
    WslNotInstalled,
    /// WSL 커널/패키지 업데이트가 필요하다.
    WslOutdated,
    /// 가상 머신 플랫폼 기능 또는 BIOS 가상화가 꺼져 있다.
    VirtualizationDisabled,
    /// 배포판이 없고 설치 폴더에 rootfs 파일도 없다.
    RootfsMissing,
    /// `wsl --import` 실패.
    ImportFailed,
    /// 엔진 포트를 다른 프로그램이 쓰고 있다.
    PortInUse(u16),
    /// Windows(Hyper-V 등)가 예약한 포트 범위에 들어 있어 열 수 없다.
    PortReserved(u16),
    /// dockerd가 시작 직후 종료되었다.
    DockerdExited,
    /// 제한 시간 안에 엔진이 응답하지 않았다.
    StartTimeout,
    /// 엔진이 실행 중이어서 할 수 없는 작업이다. (데이터 이동, 디스크 정리 등)
    EngineBusy,
    /// 데이터 이동 대상 폴더가 올바르지 않다.
    InvalidDataDir,
    /// 그 밖의 오류.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineError {
    pub kind: ErrorKind,
    /// 원본 메시지(wsl.exe 출력, dockerd 로그 마지막 줄 등). 진단용으로 그대로 보여 준다.
    pub detail: String,
}

impl EngineError {
    pub fn new(kind: ErrorKind, detail: impl Into<String>) -> Self {
        Self { kind, detail: detail.into() }
    }

    /// 한 줄 요약(한국어).
    pub fn title(&self) -> String {
        match &self.kind {
            ErrorKind::WslNotInstalled => "WSL이 설치되어 있지 않습니다".into(),
            ErrorKind::WslOutdated => "WSL 업데이트가 필요합니다".into(),
            ErrorKind::VirtualizationDisabled => "가상화 기능이 꺼져 있습니다".into(),
            ErrorKind::RootfsMissing => "엔진 설치 파일(gorae-rootfs.tar)을 찾을 수 없습니다".into(),
            ErrorKind::ImportFailed => "엔진 배포판을 설치하지 못했습니다".into(),
            ErrorKind::PortInUse(p) => format!("포트 {p}을(를) 다른 프로그램이 사용 중입니다"),
            ErrorKind::PortReserved(p) => format!("포트 {p}은(는) Windows가 예약한 포트입니다"),
            ErrorKind::DockerdExited => "Docker 엔진이 시작 직후 종료되었습니다".into(),
            ErrorKind::StartTimeout => "Docker 엔진이 제한 시간 안에 응답하지 않았습니다".into(),
            ErrorKind::EngineBusy => "엔진이 실행 중이라 할 수 없는 작업입니다".into(),
            ErrorKind::InvalidDataDir => "데이터 폴더를 사용할 수 없습니다".into(),
            ErrorKind::Other => "엔진 오류가 발생했습니다".into(),
        }
    }

    /// 해결 방법 안내(한국어).
    pub fn hint(&self) -> String {
        match &self.kind {
            ErrorKind::WslNotInstalled => "관리자 PowerShell에서 `wsl --install --no-distribution`을 실행한 뒤 PC를 다시 시작하세요.".into(),
            ErrorKind::WslOutdated => "PowerShell에서 `wsl --update`를 실행하세요.".into(),
            ErrorKind::VirtualizationDisabled => "관리자 PowerShell에서 `wsl --install --no-distribution`(가상 머신 플랫폼 기능 포함)을 실행하고 PC를 다시 시작하세요. 그래도 같으면 BIOS/UEFI 설정에서 CPU 가상화(Intel VT-x 또는 AMD-V/SVM)를 켜세요.".into(),
            ErrorKind::RootfsMissing => "Gorae를 다시 설치하세요.".into(),
            ErrorKind::ImportFailed => "아래 상세 메시지를 확인하세요. 데이터 폴더 드라이브의 여유 공간이 충분한지도 확인하세요.".into(),
            ErrorKind::PortInUse(_) => "다른 Docker 엔진(Docker Desktop 등)이 이 포트를 쓰고 있지 않은지 확인하거나, 설정에서 엔진 포트를 바꾸세요.".into(),
            ErrorKind::PortReserved(_) => "설정에서 엔진 포트를 바꾸세요. 예약된 범위는 `netsh interface ipv4 show excludedportrange protocol=tcp`로 확인할 수 있습니다.".into(),
            ErrorKind::DockerdExited => "아래 엔진 로그 마지막 줄을 확인하세요. 엔진 로그 전체는 %LOCALAPPDATA%\\gorae\\logs\\dockerd.log에 있습니다.".into(),
            ErrorKind::StartTimeout => "엔진을 다시 시작해 보세요. 반복되면 %LOCALAPPDATA%\\gorae\\logs의 로그를 확인하세요.".into(),
            ErrorKind::EngineBusy => "엔진을 중지한 뒤 다시 시도하세요.".into(),
            ErrorKind::InvalidDataDir => "비어 있는 폴더나 아직 없는 폴더를 고르세요.".into(),
            ErrorKind::Other => "아래 상세 메시지를 확인하세요.".into(),
        }
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.title())?;
        if !self.detail.is_empty() {
            write!(f, ": {}", self.detail.trim())?;
        }
        Ok(())
    }
}

impl std::error::Error for EngineError {}

/// wsl.exe 출력에 들어 있는 언어 무관 오류 코드로 원인을 분류한다.
/// 메시지 본문은 Windows 표시 언어에 따라 바뀌므로 코드(`Wsl/Service/...`, `HCS_E_...`, `0x8...`)만 본다.
pub fn classify_wsl_error(output: &str) -> Option<ErrorKind> {
    let u = output.to_ascii_uppercase();
    let has = |needles: &[&str]| needles.iter().any(|n| u.contains(n));
    if has(&[
        "HCS_E_HYPERV_NOT_INSTALLED",
        "0X80370102",
        "HCS_E_SERVICE_NOT_AVAILABLE",
        "0X80370114",
        "VIRTUALMACHINEPLATFORM",
    ]) {
        return Some(ErrorKind::VirtualizationDisabled);
    }
    if has(&["WSL_E_WSL2_NEEDS_KERNEL_UPDATE", "0X800701BC", "WSL_E_UPDATE_REQUIRED"]) {
        return Some(ErrorKind::WslOutdated);
    }
    if has(&[
        "WSL_E_WSL_OPTIONAL_COMPONENT_REQUIRED",
        "WSL_E_NOT_INSTALLED",
        "0X8007019E",
        "ERROR_LINUX_SUBSYSTEM_NOT_PRESENT",
        "WSL_E_WSL_NOT_INSTALLED",
    ]) {
        return Some(ErrorKind::WslNotInstalled);
    }
    None
}

/// 배포판이 없다는 오류인지.
pub fn is_distro_not_found(output: &str) -> bool {
    output.to_ascii_uppercase().contains("WSL_E_DISTRO_NOT_FOUND")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_real_distro_not_found_message() {
        // 이 PC(한국어 Windows, WSL 3.0.5)에서 수집한 실제 출력
        let out = "제공된 이름의 배포가 없습니다.\n오류 코드: Wsl/Service/WSL_E_DISTRO_NOT_FOUND\n";
        assert!(is_distro_not_found(out));
        assert_eq!(classify_wsl_error(out), None);
    }

    #[test]
    fn classifies_virtualization_disabled() {
        let out = "Please enable the Virtual Machine Platform Windows feature and ensure virtualization is enabled in the BIOS.\nError code: Wsl/Service/CreateInstance/CreateVm/HCS/HCS_E_HYPERV_NOT_INSTALLED\n";
        assert_eq!(classify_wsl_error(out), Some(ErrorKind::VirtualizationDisabled));
        assert_eq!(
            classify_wsl_error("WslRegisterDistribution failed with error: 0x80370102"),
            Some(ErrorKind::VirtualizationDisabled)
        );
    }

    #[test]
    fn classifies_wsl_not_installed() {
        assert_eq!(
            classify_wsl_error("오류 코드: Wsl/WSL_E_WSL_OPTIONAL_COMPONENT_REQUIRED"),
            Some(ErrorKind::WslNotInstalled)
        );
        assert_eq!(classify_wsl_error("Error: 0x8007019e"), Some(ErrorKind::WslNotInstalled));
    }

    #[test]
    fn classifies_outdated() {
        assert_eq!(
            classify_wsl_error("Error code: Wsl/Service/CreateInstance/WSL_E_WSL2_NEEDS_KERNEL_UPDATE"),
            Some(ErrorKind::WslOutdated)
        );
    }

    #[test]
    fn unknown_error_is_none() {
        assert_eq!(classify_wsl_error("오류 코드: Wsl/Service/ERROR_VIRTUAL_DISK_LIMITATION"), None);
        assert_eq!(classify_wsl_error(""), None);
    }

    #[test]
    fn display_includes_detail() {
        let e = EngineError::new(ErrorKind::PortInUse(2375), "os error 10048");
        assert_eq!(e.to_string(), "포트 2375을(를) 다른 프로그램이 사용 중입니다: os error 10048");
    }
}
