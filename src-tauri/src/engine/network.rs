//! 사내망 대응: dockerd의 프록시와 사내 CA 인증서.
//!
//! - 프록시: dockerd 프로세스의 환경 변수(`HTTP_PROXY` 등)로 넘긴다. 이미지 pull은 dockerd가 하므로 여기에만 있으면 된다.
//!   (컨테이너 안의 프로세스에는 전달되지 않는다. 필요하면 `docker run -e`로 준다.)
//! - CA: 인증서 파일을 배포판의 `/usr/local/share/ca-certificates/gorae-ca.crt`로 복사하고 `update-ca-certificates`를 돌려서
//!   시스템 신뢰 목록에 넣는다. TLS를 가로채는 사내 프록시나 사설 레지스트리의 인증서를 dockerd가 믿게 된다.
//! 둘 다 dockerd를 시작할 때 적용되므로 값을 바꾸면 엔진을 다시 시작해야 한다.

use std::path::{Path, PathBuf};

use super::error::{EngineError, ErrorKind};
use super::wsl;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Network {
    pub http_proxy: String,
    pub https_proxy: String,
    pub no_proxy: String,
    pub ca_cert: Option<PathBuf>,
}

const CA_TARGET: &str = "/usr/local/share/ca-certificates/gorae-ca.crt";

impl Network {
    /// dockerd 앞에 붙일 `KEY=VALUE` 목록. Go는 대문자·소문자 둘 다 보므로 둘 다 준다.
    pub fn env_args(&self) -> Vec<String> {
        let mut v = Vec::new();
        for (name, value) in [("HTTP_PROXY", &self.http_proxy), ("HTTPS_PROXY", &self.https_proxy), ("NO_PROXY", &self.no_proxy)] {
            let value = value.trim();
            if !value.is_empty() {
                v.push(format!("{name}={value}"));
                v.push(format!("{}={value}", name.to_lowercase()));
            }
        }
        v
    }

    /// 입력값 검사. 줄바꿈·공백이 들어간 프록시 주소는 명령줄을 깨뜨리므로 받지 않는다.
    pub fn validate(&self) -> Result<(), String> {
        for (label, value) in [("HTTP 프록시", &self.http_proxy), ("HTTPS 프록시", &self.https_proxy)] {
            let v = value.trim();
            if v.is_empty() {
                continue;
            }
            if v.chars().any(char::is_whitespace) {
                return Err(format!("{label} 주소에 공백을 넣을 수 없습니다"));
            }
            if !(v.starts_with("http://") || v.starts_with("https://") || v.starts_with("socks5://")) {
                return Err(format!("{label} 주소는 http://, https://, socks5:// 로 시작해야 합니다 (예: http://proxy.example.com:8080)"));
            }
        }
        if self.no_proxy.chars().any(|c| c == '\n' || c == '\r') {
            return Err("프록시 제외 목록에 줄바꿈을 넣을 수 없습니다".into());
        }
        if let Some(p) = &self.ca_cert {
            check_ca_file(p)?;
        }
        Ok(())
    }
}

/// `C:\dir\file.pem` → `/mnt/c/dir/file.pem`. 드라이브 경로가 아니면(UNC 등) None.
pub fn windows_to_wsl_path(p: &Path) -> Option<String> {
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let mut chars = s.chars();
    let drive = chars.next().filter(char::is_ascii_alphabetic)?;
    if chars.next() != Some(':') {
        return None;
    }
    let rest = chars.as_str().replace('\\', "/");
    if !rest.starts_with('/') {
        return None;
    }
    Some(format!("/mnt/{}{}", drive.to_ascii_lowercase(), rest))
}

/// PEM 인증서 파일인지 확인한다(DER 파일은 `update-ca-certificates`가 조용히 무시한다).
pub fn check_ca_file(p: &Path) -> Result<(), String> {
    let bytes = std::fs::read(p).map_err(|e| format!("인증서 파일을 읽을 수 없습니다: {} ({e})", p.display()))?;
    if !String::from_utf8_lossy(&bytes).contains("-----BEGIN CERTIFICATE-----") {
        return Err(format!("PEM 형식(-----BEGIN CERTIFICATE-----)의 인증서 파일이어야 합니다: {}", p.display()));
    }
    if windows_to_wsl_path(p).is_none() {
        return Err(format!("드라이브 문자 경로(예: C:\\certs\\ca.pem)의 파일만 쓸 수 있습니다: {}", p.display()));
    }
    Ok(())
}

/// 배포판의 신뢰 인증서를 설정에 맞춘다. 설정이 없으면 이전에 넣은 것을 지운다.
pub async fn apply_ca(ca: Option<&Path>) -> Result<(), EngineError> {
    const INSTALL: &str = "set -e; install -d /usr/local/share/ca-certificates; cp \"$1\" /usr/local/share/ca-certificates/gorae-ca.crt; update-ca-certificates >/dev/null";
    const REMOVE: &str = "[ -f /usr/local/share/ca-certificates/gorae-ca.crt ] || exit 0; rm -f /usr/local/share/ca-certificates/gorae-ca.crt; update-ca-certificates >/dev/null";
    let out = match ca {
        Some(p) => {
            check_ca_file(p).map_err(|m| EngineError::new(ErrorKind::Other, m))?;
            let wsl_path = windows_to_wsl_path(p).expect("check_ca_file이 확인함");
            wsl::exec("/bin/sh", ["-c", INSTALL, "sh", &wsl_path]).await?
        }
        None => wsl::exec("/bin/sh", ["-c", REMOVE]).await?,
    };
    if out.success() {
        tracing::info!(ca = ca.is_some(), target = CA_TARGET, "CA 인증서 적용");
        Ok(())
    } else {
        Err(EngineError::new(ErrorKind::Other, format!("CA 인증서를 배포판에 넣지 못했습니다: {}", out.message())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_args_cover_both_cases_and_skip_empty() {
        let n = Network { http_proxy: "http://p:8080".into(), https_proxy: "".into(), no_proxy: " localhost,10.0.0.0/8 ".into(), ca_cert: None };
        assert_eq!(
            n.env_args(),
            ["HTTP_PROXY=http://p:8080", "http_proxy=http://p:8080", "NO_PROXY=localhost,10.0.0.0/8", "no_proxy=localhost,10.0.0.0/8"]
        );
        assert!(Network::default().env_args().is_empty());
    }

    #[test]
    fn validates_proxy_urls() {
        let ok = Network { http_proxy: "http://user:pw@proxy.corp:3128".into(), ..Default::default() };
        assert!(ok.validate().is_ok());
        let bad = Network { http_proxy: "proxy.corp:3128".into(), ..Default::default() };
        assert!(bad.validate().unwrap_err().contains("http://"));
        let space = Network { https_proxy: "http://a b".into(), ..Default::default() };
        assert!(space.validate().unwrap_err().contains("공백"));
    }

    #[test]
    fn converts_windows_paths_for_wsl() {
        assert_eq!(windows_to_wsl_path(Path::new(r"C:\certs\사내 CA.pem")).as_deref(), Some("/mnt/c/certs/사내 CA.pem"));
        assert_eq!(windows_to_wsl_path(Path::new(r"\\?\D:\a\b.crt")).as_deref(), Some("/mnt/d/a/b.crt"));
        assert_eq!(windows_to_wsl_path(Path::new(r"\\server\share\ca.pem")), None);
        assert_eq!(windows_to_wsl_path(Path::new(r"relative\ca.pem")), None);
        assert_eq!(windows_to_wsl_path(Path::new("C:")), None);
    }

    #[test]
    fn rejects_non_pem_ca_file() {
        let dir = std::env::temp_dir().join(format!("gorae-ca-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let der = dir.join("der.cer");
        std::fs::write(&der, [0x30u8, 0x82, 0x01, 0x0a]).unwrap();
        assert!(check_ca_file(&der).unwrap_err().contains("PEM"));
        let pem = dir.join("ok.pem");
        std::fs::write(&pem, "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n").unwrap();
        assert!(check_ca_file(&pem).is_ok());
        assert!(check_ca_file(&dir.join("missing.pem")).unwrap_err().contains("읽을 수 없습니다"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
