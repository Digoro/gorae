//! 게시 포트 포워딩을 컨테이너 변경에 맞춘다.
//! 엔진이 실행 중인 동안 `ChangeFeed`의 알림(컨테이너 시작·중지·삭제 등)이 올 때마다 실행 중 컨테이너의
//! 게시 포트를 다시 읽어 `PortForwarder`가 연 Windows 리스너를 맞춘다. 엔진이 멈추면 전부 닫는다.

use std::collections::BTreeSet;
use std::sync::Arc;

use tokio::sync::watch;

use super::client::DockerApi;
use crate::engine::portfwd::{PortForwarder, wsl_resolver};
use crate::engine::Engine;

pub async fn run(engine: Arc<Engine>, mut changes: watch::Receiver<u64>) {
    {
        let mut state = engine.subscribe();
        loop {
            if state.wait_for(|s| s.is_running()).await.is_err() {
                return;
            }
            let mut fwd = PortForwarder::new(wsl_resolver());
            let api = DockerApi::connect(engine.config().port);
            changes.mark_changed(); // 시작하자마자 한 번 맞춘다
            while state.borrow().is_running() {
                tokio::select! {
                    r = changes.changed() => {
                        if r.is_err() {
                            return;
                        }
                    }
                    _ = state.wait_for(|s| !s.is_running()) => break,
                }
                let Ok(api) = &api else { continue };
                match api.forward_ports().await {
                    Ok(ports) => fwd.reconcile(&ports.into_iter().collect::<BTreeSet<_>>()).await,
                    Err(e) => tracing::warn!(error = %e, "게시 포트를 읽지 못했습니다"),
                }
            }
            // fwd가 drop되면서 모든 리스너가 닫힌다.
        }
    }
}
