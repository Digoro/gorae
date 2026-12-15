//! 설정 로드/저장. 위치: %APPDATA%\gorae\config.toml
//!
//! 엔진, 화면, 트레이/자동 시작 항목이 있다. 프록시, CA 등은 6단계에서 추가한다.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DEFAULT_ENGINE_PORT: u16 = 2375;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Windows 쪽 엔진 포트. 항상 127.0.0.1에만 연다.
    pub engine_port: u16,
    /// 엔진 데이터(배포판 VHD) 폴더. 없으면 기본값 %LOCALAPPDATA%\gorae\wsl.
    pub data_dir: Option<PathBuf>,
    /// 화면 테마. "dark" 또는 "light".
    pub theme: String,
    /// Windows 로그인 때 트레이로 자동 실행. 실제 등록은 레지스트리 Run 키(autostart.rs)가 하고, 이 값은 사용자의 선택을 기억한다.
    pub autostart: bool,
    /// 창을 닫아도 트레이에서 계속 실행. 끄면 창을 닫을 때 엔진도 종료하고 앱을 끝낸다.
    pub tray_on_close: bool,
    /// 터미널의 docker 명령 연동(DOCKER_HOST, PATH, context)을 켜 두었는지. 켜 두었으면 시작할 때 경로가 맞는지 확인한다.
    pub docker_integration: bool,
    /// 사내 프록시. 비우면 쓰지 않는다. 예: http://proxy.example.com:8080
    pub http_proxy: String,
    pub https_proxy: String,
    pub no_proxy: String,
    /// 사내 CA 인증서(PEM) 경로. dockerd가 이 인증서를 믿게 한다.
    pub ca_cert: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            engine_port: DEFAULT_ENGINE_PORT,
            data_dir: None,
            theme: "dark".to_string(), autostart: false,
            tray_on_close: true,
            docker_integration: false,
            http_proxy: String::new(),
            https_proxy: String::new(),
            no_proxy: String::new(),
            ca_cert: None,
        }
    }
}

impl Config {
    /// 실제로 쓸 데이터 폴더.
    pub fn data_dir(&self) -> PathBuf {
        self.data_dir.clone().unwrap_or_else(paths::default_data_dir)
    }

    /// 파일에서 읽는다. 파일이 없으면 기본값. 형식이 깨졌으면 오류.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// 파일로 저장한다. 임시 파일에 쓴 뒤 바꿔치기해서 중간에 끊겨도 깨지지 않게 한다.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Gorae가 쓰는 표준 경로.
pub mod paths {
    use std::path::PathBuf;

    fn env_dir(var: &str) -> PathBuf {
        std::env::var_os(var).map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
    }

    /// %APPDATA%\gorae\config.toml
    pub fn config_file() -> PathBuf {
        env_dir("APPDATA").join("gorae").join("config.toml")
    }

    /// %LOCALAPPDATA%\gorae\logs
    pub fn log_dir() -> PathBuf {
        env_dir("LOCALAPPDATA").join("gorae").join("logs")
    }

    /// %LOCALAPPDATA%\gorae\wsl
    pub fn default_data_dir() -> PathBuf {
        env_dir("LOCALAPPDATA").join("gorae").join("wsl")
    }

    /// %APPDATA%\gorae\integration.json (Docker 연동을 켜기 전 값)
    pub fn integration_state() -> PathBuf {
        env_dir("APPDATA").join("gorae").join("integration.json")
    }

    /// docker 설정 폴더. docker CLI와 같은 규칙: `DOCKER_CONFIG`, 없으면 `%USERPROFILE%\.docker`.
    pub fn docker_config_dir() -> PathBuf {
        if let Some(p) = std::env::var_os("DOCKER_CONFIG") {
            return PathBuf::from(p);
        }
        env_dir("USERPROFILE").join(".docker")
    }

    /// 번들된 docker.exe가 있는 폴더(안에 `cli-plugins\`). 설치 폴더의 `bin\`.
    /// 개발 중에는 `GORAE_CLI_DIR`(예: dist\cli)로 지정할 수 있다.
    pub fn cli_dir() -> PathBuf {
        if let Some(p) = std::env::var_os("GORAE_CLI_DIR") {
            return PathBuf::from(p);
        }
        std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("bin"))).unwrap_or_else(|| PathBuf::from("bin"))
    }

    /// 배포판 rootfs. 설치 폴더(gorae.exe 옆)의 gorae-rootfs.tar.
    /// 개발 중에는 `GORAE_ROOTFS` 환경변수로 dist\gorae-rootfs.tar를 지정할 수 있다.
    pub fn rootfs() -> PathBuf {
        if let Some(p) = std::env::var_os("GORAE_ROOTFS") {
            return PathBuf::from(p);
        }
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("gorae-rootfs.tar")))
            .unwrap_or_else(|| PathBuf::from("gorae-rootfs.tar"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults() {
        let c: Config = toml::from_str("").unwrap();
        assert_eq!(c, Config::default());
        let c: Config = toml::from_str("engine_port = 2380").unwrap();
        assert_eq!(c.engine_port, 2380);
        assert_eq!(c.data_dir, None);
    }

    #[test]
    fn roundtrip_with_korean_path() {
        let dir = std::env::temp_dir().join(format!("gorae-config-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        let c = Config {
            engine_port: 2376,
            data_dir: Some(PathBuf::from(r"D:\고래\wsl")),
            theme: "light".to_string(),
            autostart: true,
            tray_on_close: false,
            docker_integration: true,
            http_proxy: "http://proxy.corp:3128".into(),
            https_proxy: String::new(),
            no_proxy: "localhost".into(),
            ca_cert: Some(PathBuf::from(r"C:\certs\사내.pem")),
        };
        c.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), c);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn load_missing_file_is_default() {
        let p = std::env::temp_dir().join("gorae-no-such-dir").join("config.toml");
        assert_eq!(Config::load(&p).unwrap(), Config::default());
    }

    #[test]
    fn broken_file_is_error() {
        let dir = std::env::temp_dir().join(format!("gorae-config-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "engine_port = \"abc\"").unwrap();
        assert!(Config::load(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn data_dir_default() {
        let c = Config::default();
        assert!(c.data_dir().ends_with(r"gorae\wsl"));
    }
}
