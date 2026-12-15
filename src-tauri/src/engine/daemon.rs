//! dockerd 프로세스 실행과 감시.
//!
//! `wsl.exe -d gorae -u root --exec /usr/bin/dockerd -H unix:///var/run/docker.sock`를 띄우고 계속 붙들고 있는다.
//! 이 wsl.exe가 없어지면 WSL이 약 10초 안에 dockerd를 끝내므로(실측), Gorae가 살아 있는 동안 유지한다.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::watch;

use super::decode::decode_wsl_output;
use super::error::{EngineError, ErrorKind, classify_wsl_error};
use super::wsl;

/// dockerd 실행 인자. TCP는 열지 않는다(중계가 담당).
pub const DOCKERD: &str = "/usr/bin/dockerd";
pub const DOCKERD_ARGS: [&str; 2] = ["-H", "unix:///var/run/docker.sock"];

/// 오류 안내에 붙일 dockerd 로그 줄 수.
const TAIL_LINES: usize = 15;
/// 이 크기를 넘으면 시작할 때 이전 로그를 dockerd.log.1로 넘긴다.
const LOG_ROTATE_BYTES: u64 = 10 * 1024 * 1024;

/// dockerd 종료 정보.
#[derive(Debug, Clone)]
pub struct DaemonExit {
    pub code: Option<i32>,
    /// wsl.exe 자체가 낸 메시지(VM 시작 실패 등). 비어 있을 수 있다.
    pub wsl_message: String,
    /// dockerd 로그 마지막 줄들.
    pub log_tail: String,
}

impl DaemonExit {
    /// 종료 원인을 EngineError로 바꾼다. wsl.exe 오류 코드가 있으면 그것을 우선한다.
    pub fn to_error(&self) -> EngineError {
        if let Some(kind) = classify_wsl_error(&self.wsl_message) {
            return EngineError::new(kind, self.wsl_message.trim());
        }
        let mut detail = String::new();
        if !self.wsl_message.trim().is_empty() {
            detail.push_str(self.wsl_message.trim());
            detail.push('\n');
        }
        detail.push_str(self.log_tail.trim());
        if detail.trim().is_empty() {
            detail = format!("종료 코드 {:?}", self.code);
        }
        EngineError::new(ErrorKind::DockerdExited, detail)
    }
}

pub struct Daemon {
    kill_tx: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    exit: watch::Receiver<Option<DaemonExit>>,
}

impl Daemon {
    /// dockerd를 띄운다. 로그는 `<log_dir>/dockerd.log`에 덧붙인다.
    ///
    /// `env`는 `KEY=VALUE` 목록(프록시). 있으면 `/usr/bin/env`를 앞세워 dockerd 프로세스의 환경 변수로 넘긴다.
    pub fn spawn(log_dir: &Path, env: &[String]) -> Result<Self, EngineError> {
        let log_path = prepare_log(log_dir);
        let args = if env.is_empty() {
            wsl::exec_args(DOCKERD, DOCKERD_ARGS)
        } else {
            let rest = env.iter().map(String::as_str).chain([DOCKERD]).chain(DOCKERD_ARGS);
            wsl::exec_args("/usr/bin/env", rest)
        };
        let mut child = wsl::command(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| wsl::spawn_error(&e))?;
        tracing::info!(pid = child.id(), "dockerd 실행");

        let stdout = child.stdout.take().expect("stdout piped");
        let stderr = child.stderr.take().expect("stderr piped");
        let tail = Arc::new(Mutex::new(VecDeque::with_capacity(TAIL_LINES)));

        // dockerd 로그(stderr, UTF-8)를 줄 단위로 파일과 tail에 남긴다.
        let log_task = tokio::spawn(pump_log(stderr, log_path, tail.clone()));
        // wsl.exe 자체 메시지(stdout)는 짧으므로 끝까지 모아서 디코딩한다.
        let out_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            let mut stdout = stdout;
            let _ = stdout.read_to_end(&mut buf).await;
            decode_wsl_output(&buf)
        });

        let (tx, rx) = watch::channel(None);
        let (kill_tx, kill_rx) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(async move {
            // 종료나 kill 요청을 기다린다. 폴링하지 않으므로 유휴 시 깨어나지 않는다.
            let mut child = child;
            let status = tokio::select! {
                s = child.wait() => s.ok(),
                _ = kill_rx => {
                    let _ = child.kill().await;
                    child.wait().await.ok()
                }
            };
            let _ = log_task.await;
            let wsl_message = out_task.await.unwrap_or_default();
            let log_tail = tail.lock().unwrap().iter().cloned().collect::<Vec<_>>().join("\n");
            let exit = DaemonExit { code: status.and_then(|s| s.code()), wsl_message, log_tail };
            tracing::info!(code = ?exit.code, "dockerd 프로세스 종료");
            let _ = tx.send(Some(exit));
        });

        Ok(Self { kill_tx: Mutex::new(Some(kill_tx)), exit: rx })
    }

    /// 종료 감시용 수신기. 값이 `Some`이 되면 끝난 것이다.
    pub fn exit_receiver(&self) -> watch::Receiver<Option<DaemonExit>> {
        self.exit.clone()
    }

    pub fn has_exited(&self) -> bool {
        self.exit.borrow().is_some()
    }

    /// dockerd를 붙들고 있는 wsl.exe를 끝낸다. (배포판 정리는 호출자가 `wsl -t`로 한다)
    pub async fn kill(&self) {
        if let Some(tx) = self.kill_tx.lock().unwrap().take() {
            let _ = tx.send(());
        }
        let mut rx = self.exit.clone();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(10), rx.wait_for(|e| e.is_some())).await;
    }
}

async fn pump_log(stderr: tokio::process::ChildStderr, log_path: Option<PathBuf>, tail: Arc<Mutex<VecDeque<String>>>) {
    let mut file = match &log_path {
        Some(p) => tokio::fs::OpenOptions::new().create(true).append(true).open(p).await.ok(),
        None => None,
    };
    let mut lines = BufReader::new(stderr).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(f) = file.as_mut() {
            let _ = f.write_all(line.as_bytes()).await;
            let _ = f.write_all(b"\n").await;
        }
        let mut t = tail.lock().unwrap();
        if t.len() == TAIL_LINES {
            t.pop_front();
        }
        t.push_back(line);
    }
    if let Some(mut f) = file {
        let _ = f.flush().await;
    }
}

/// 로그 폴더를 만들고, 로그가 크면 한 번 넘긴다. 실패해도 엔진 실행은 계속한다.
fn prepare_log(log_dir: &Path) -> Option<PathBuf> {
    std::fs::create_dir_all(log_dir).ok()?;
    let path = log_dir.join("dockerd.log");
    if std::fs::metadata(&path).map(|m| m.len() > LOG_ROTATE_BYTES).unwrap_or(false) {
        let _ = std::fs::rename(&path, log_dir.join("dockerd.log.1"));
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_prefers_wsl_error_code() {
        let e = DaemonExit {
            code: Some(-1),
            wsl_message: "오류 코드: Wsl/Service/CreateInstance/CreateVm/HCS/HCS_E_HYPERV_NOT_INSTALLED".into(),
            log_tail: String::new(),
        }
        .to_error();
        assert_eq!(e.kind, ErrorKind::VirtualizationDisabled);
    }

    #[test]
    fn exit_uses_log_tail() {
        let e = DaemonExit {
            code: Some(1),
            wsl_message: String::new(),
            log_tail: "level=info msg=starting\nfailed to start daemon: error initializing graphdriver".into(),
        }
        .to_error();
        assert_eq!(e.kind, ErrorKind::DockerdExited);
        assert!(e.detail.contains("graphdriver"));
    }

    #[test]
    fn exit_without_any_output() {
        let e = DaemonExit { code: Some(1), wsl_message: String::new(), log_tail: String::new() }.to_error();
        assert_eq!(e.detail, "종료 코드 Some(1)");
    }
}
