//! 변경 알림: 엔진이 실행 중일 때만 Docker 이벤트(`/events`)를 구독하고,
//! 컨테이너·이미지가 바뀌면 `revision` 숫자를 올린다. UI는 숫자가 바뀔 때 목록을 다시 읽는다.
//! 연결이 끊기면 백오프하며 다시 연결하고, 다시 연결할 때도 한 번 알려서 놓친 변경을 따라잡게 한다.
//! 이벤트가 없으면 아무 작업도 하지 않는다(폴링 없음).

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::client::DockerApi;
use crate::engine::Engine;

/// 이벤트가 몰릴 때 한 번으로 합치는 시간.
const DEBOUNCE: Duration = Duration::from_millis(150);
const BACKOFF_START: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(10);

pub struct ChangeFeed {
    rx: watch::Receiver<u64>,
    task: JoinHandle<()>,
}

impl ChangeFeed {
    pub fn spawn(engine: Arc<Engine>) -> Self {
        let (tx, rx) = watch::channel(0u64);
        let task = tokio::spawn(run(engine, tx));
        Self { rx, task }
    }

    /// 값이 바뀌면 목록을 다시 읽으라는 뜻이다.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.rx.clone()
    }
}

impl Drop for ChangeFeed {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn bump(tx: &watch::Sender<u64>) {
    tx.send_modify(|n| *n += 1);
}

async fn run(engine: Arc<Engine>, tx: watch::Sender<u64>) {
    let mut state = engine.subscribe();
    loop {
        // 엔진이 실행 중이 될 때까지 기다린다.
        if state.wait_for(|s| s.is_running()).await.is_err() {
            return;
        }
        let mut backoff = BACKOFF_START;
        // 실행 중인 동안 연결을 유지한다.
        while state.borrow().is_running() {
            let port = engine.config().port;
            match DockerApi::connect_for_streams(port) {
                Ok(api) => {
                    // (재)연결 직후 한 번 알린다.
                    bump(&tx);
                    let ended = tokio::select! {
                        r = pump_events(&api, &tx) => Some(r),
                        _ = state.wait_for(|s| !s.is_running()) => None,
                    };
                    match ended {
                        None => break, // 엔진이 멈춤: 바깥 루프에서 다시 실행을 기다린다
                        Some(Ok(())) => backoff = BACKOFF_START, // 스트림이 정상 종료: 바로 다시 연결
                        Some(Err(e)) => tracing::warn!(error = %e, "Docker 이벤트 스트림 오류"),
                    }
                }
                Err(e) => tracing::warn!(error = %e, "Docker 연결 실패"),
            }
            tokio::select! {
                _ = tokio::time::sleep(backoff) => {}
                _ = state.wait_for(|s| !s.is_running()) => break,
            }
            backoff = (backoff * 2).min(BACKOFF_MAX);
        }
    }
}

/// 이벤트를 받아 디바운스한 뒤 알린다. 스트림이 끝나면 Ok, 오류면 Err.
async fn pump_events(api: &DockerApi, tx: &watch::Sender<u64>) -> Result<(), super::client::DockerError> {
    let mut stream = Box::pin(api.events());
    loop {
        match stream.next().await {
            None => return Ok(()),
            Some(Err(e)) => return Err(e),
            Some(Ok(())) => {}
        }
        // 짧은 시간 안에 이어서 오는 이벤트는 한 번으로 합친다.
        loop {
            match tokio::time::timeout(DEBOUNCE, stream.next()).await {
                Err(_) => break, // 조용해졌다
                Ok(None) => {
                    bump(tx);
                    return Ok(());
                }
                Ok(Some(Err(e))) => {
                    bump(tx);
                    return Err(e);
                }
                Ok(Some(Ok(()))) => {}
            }
        }
        bump(tx);
    }
}
