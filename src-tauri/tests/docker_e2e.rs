//! 실제 엔진에 대한 docker 모듈 종단 간 테스트. 기본 실행에서는 건너뛴다.
//!   cargo test --test docker_e2e -- --ignored --test-threads=1
//! 개발 PC의 엔진이 꺼져 있어야 한다. 시험용 컨테이너(`gorae-e2e-*`)는 시작 전과 끝난 뒤에 지운다.

use std::time::Duration;

use futures_util::StreamExt;
use gorae::config::Config;
use gorae::docker::model::{LogLevel, StateKind};
use gorae::docker::watch::ChangeFeed;
use gorae::docker::DockerApi;
use gorae::engine::{wsl, Engine, EngineConfig};

const PORT: u16 = 23751;
const HOST_PORT: &str = "18080";

fn test_config() -> EngineConfig {
    let cfg = Config::load(&gorae::config::paths::config_file()).unwrap_or_default();
    let mut e = EngineConfig::from_config(&cfg);
    e.port = PORT;
    e
}

/// 배포판 안에서 docker CLI를 실행한다(시험 준비·정리용).
async fn cli(args: &[&str]) -> String {
    let out = wsl::exec("/usr/bin/docker", args.iter().copied()).await.expect("wsl 실행");
    assert!(out.success(), "docker {args:?} 실패: {}", out.message());
    out.stdout
}

async fn cleanup() {
    let _ = wsl::exec("/usr/bin/docker", ["rm", "-f", "gorae-e2e-run", "gorae-e2e-fail"]).await;
}

/// 변경 알림 숫자가 `from`에서 바뀔 때까지 기다린다.
async fn wait_change(rx: &mut tokio::sync::watch::Receiver<u64>) {
    tokio::time::timeout(Duration::from_secs(15), rx.changed()).await.expect("변경 알림이 오지 않음").unwrap();
    // 이어서 오는 알림(디바운스 뒤)이 있을 수 있어 잠깐 기다렸다가 비운다.
    tokio::time::sleep(Duration::from_millis(400)).await;
    rx.borrow_and_update();
}

#[tokio::test]
#[ignore = "WSL과 gorae 배포판 필요"]
async fn lists_controls_logs_stats_and_events() {
    let engine = Engine::new(test_config());
    engine.start().await.expect("엔진 시작");
    let feed = ChangeFeed::spawn(engine.clone());
    let mut rev = feed.subscribe();

    let api = DockerApi::connect(PORT).unwrap();

    // 버전
    let v = api.version().await.unwrap();
    assert!(v.version.starts_with(|c: char| c.is_ascii_digit()), "{v:?}");

    // 시험 준비: 이미지가 없으면 받는다. (처음 연결 알림은 비운다)
    let _ = tokio::time::timeout(Duration::from_secs(5), rev.changed()).await;
    rev.borrow_and_update();
    cleanup().await;
    cli(&["pull", "-q", "alpine"]).await;
    rev.borrow_and_update();

    // 컨테이너 둘: 계속 실행(포트 게시, 환경 변수, 로그) / 코드 3으로 종료
    cli(&[
        "run", "-d", "--init", "--name", "gorae-e2e-run", "-p", &format!("{HOST_PORT}:80"),
        "-e", "APP_MODE=test", "-e", "DB_PASSWORD=s3cret=1", "--restart", "unless-stopped",
        "alpine", "sh", "-c", "echo hello; echo '[error] boom' >&2; exec sleep 600",
    ])
    .await;
    // 종료 코드 3이 의도된 동작이라 CLI의 종료 코드는 확인하지 않는다.
    let out = wsl::exec("/usr/bin/docker", ["run", "--name", "gorae-e2e-fail", "alpine", "sh", "-c", "exit 3"]).await.unwrap();
    assert_eq!(out.code, Some(3), "{}", out.message());
    wait_change(&mut rev).await;

    // 목록
    let rows = api.list_containers().await.unwrap();
    let run = rows.iter().find(|c| c.name == "gorae-e2e-run").expect("실행 컨테이너");
    assert_eq!(run.state.kind, StateKind::Running, "{:?}", run.state);
    assert!(run.state.label.starts_with("실행 중"), "{}", run.state.label);
    assert_eq!(run.ports, format!("{HOST_PORT}→80"));
    assert_eq!(run.image, "alpine");
    assert_eq!(run.short_id.len(), 12);
    let fail = rows.iter().find(|c| c.name == "gorae-e2e-fail").expect("실패 컨테이너");
    assert_eq!((fail.state.kind, fail.state.label.as_str()), (StateKind::Failed, "오류 종료 (3)"));
    assert_eq!(fail.ports, "—");

    // 이미지: alpine은 컨테이너가 쓰므로 사용 중
    let (images, total) = api.list_images().await.unwrap();
    let alpine = images.iter().find(|i| i.repo == "alpine").expect("alpine 이미지");
    assert!(alpine.in_use);
    assert!(total > 0 && alpine.size > 0);
    assert!(!alpine.size_label.is_empty());

    // 상세
    let d = api.inspect("gorae-e2e-run").await.unwrap();
    assert_eq!(d.name, "gorae-e2e-run");
    assert_eq!(d.image, "alpine");
    assert!(d.command.contains("sh -c"), "{}", d.command);
    assert_eq!(d.restart_policy, "unless-stopped");
    assert_eq!(d.created_at.len(), 16, "{}", d.created_at);
    assert_eq!(d.network, "bridge");
    assert!(d.ip.starts_with("172."), "{}", d.ip);
    assert!(d.ports.iter().any(|p| p.text.ends_with(&format!(":{HOST_PORT} → 80/tcp"))), "{:?}", d.ports);
    let pw = d.env.iter().find(|e| e.key == "DB_PASSWORD").unwrap();
    assert!(pw.secret);
    assert_eq!(pw.value, "s3cret=1");
    assert!(!d.env.iter().find(|e| e.key == "APP_MODE").unwrap().secret);

    // 로그
    let mut logs = Vec::new();
    let mut s = Box::pin(api.logs("gorae-e2e-run", 50, false));
    while let Some(chunk) = s.next().await {
        logs.extend(chunk.unwrap());
    }
    let hello = logs.iter().find(|l| l.text == "hello").expect("stdout 줄");
    assert!(!hello.stderr);
    assert_eq!(hello.time.len(), 8);
    let boom = logs.iter().find(|l| l.text == "[error] boom").expect("stderr 줄");
    assert!(boom.stderr);
    assert_eq!(boom.level, LogLevel::Error);

    // 사용량: 1초 간격으로 두 번 받는다
    let mut st = Box::pin(api.stats("gorae-e2e-run"));
    for _ in 0..2 {
        let s = tokio::time::timeout(Duration::from_secs(10), st.next()).await.expect("stats 시간 초과").unwrap().unwrap();
        assert!(s.cpu_percent >= 0.0 && s.cpu_percent < 400.0, "{s:?}");
        assert!(s.mem_bytes > 0 && s.mem_limit > 0, "{s:?}");
    }
    drop(st);

    // 조작 + 이벤트: 중지 → 목록 갱신 알림 → 시작 → 재시작
    api.stop_container("gorae-e2e-run").await.unwrap();
    wait_change(&mut rev).await;
    let st = api.inspect("gorae-e2e-run").await.unwrap().state;
    assert_ne!(st.kind, StateKind::Running, "{st:?}");
    api.start_container("gorae-e2e-run").await.unwrap();
    wait_change(&mut rev).await;
    assert_eq!(api.inspect("gorae-e2e-run").await.unwrap().state.kind, StateKind::Running);
    api.restart_container("gorae-e2e-run").await.unwrap();
    wait_change(&mut rev).await;
    assert_eq!(api.inspect("gorae-e2e-run").await.unwrap().state.kind, StateKind::Running);

    // 오류 메시지는 엔진이 준 문구 그대로
    let err = api.start_container("gorae-e2e-nonexistent").await.unwrap_err();
    assert!(err.message.to_lowercase().contains("no such container"), "{err}");

    // 정리하면 목록에서 사라진다
    cleanup().await;
    wait_change(&mut rev).await;
    let rows = api.list_containers().await.unwrap();
    assert!(rows.iter().all(|c| !c.name.starts_with("gorae-e2e-")));

    // 엔진을 멈추면 이벤트 구독도 멈추고(작업이 남지 않음), 다시 켜면 알림이 온다.
    drop(feed);
    engine.stop().await.expect("엔진 중지");
}

#[tokio::test]
#[ignore = "WSL과 gorae 배포판 필요"]
async fn feed_reconnects_after_engine_restart() {
    let engine = Engine::new(test_config());
    let feed = ChangeFeed::spawn(engine.clone());
    let mut rev = feed.subscribe();

    // 엔진이 꺼져 있는 동안은 알림이 없다.
    assert!(tokio::time::timeout(Duration::from_millis(500), rev.changed()).await.is_err());

    engine.start().await.expect("엔진 시작");
    tokio::time::timeout(Duration::from_secs(10), rev.changed()).await.expect("시작 뒤 알림 없음").unwrap();
    rev.borrow_and_update();

    engine.stop().await.expect("엔진 중지");
    assert!(tokio::time::timeout(Duration::from_millis(800), rev.changed()).await.is_err(), "중지 중에 알림이 옴");

    // 다시 켜면 (재)연결 알림이 온다 → UI가 목록을 새로 읽는다.
    engine.start().await.expect("엔진 재시작");
    tokio::time::timeout(Duration::from_secs(10), rev.changed()).await.expect("재시작 뒤 알림 없음").unwrap();
    engine.stop().await.expect("엔진 중지");
}
