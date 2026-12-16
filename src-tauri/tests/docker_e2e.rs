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

/// 삭제·이미지 받기·compose 묶음·run 명령을 실제 엔진으로 확인한다.
/// 시험용 이름은 모두 `gorae-e2e-`로 시작하고, 시작 전과 끝난 뒤에 지운다.
#[tokio::test]
#[ignore = "WSL과 gorae 배포판 필요"]
async fn removal_pull_projects_and_run_command() {
    use gorae::docker::pull::{friendly_remove_error, PullTracker};

    async fn wipe() {
        let _ = wsl::exec("/usr/bin/docker", ["rm", "-f", "gorae-e2e-c1", "gorae-e2e-c2", "gorae-e2e-c3"]).await;
        let _ = wsl::exec("/usr/bin/docker", ["rmi", "-f", "gorae-e2e-uniq:1", "gorae-e2e-dang:1"]).await;
    }

    let engine = Engine::new(test_config());
    engine.start().await.expect("엔진 시작");
    let api = DockerApi::connect(PORT).unwrap();
    wipe().await;

    // 이미지 받기: 진행 줄을 모아 끝 상태를 확인한다.
    let _ = wsl::exec("/usr/bin/docker", ["rmi", "hello-world"]).await;
    let mut tracker = PullTracker::default();
    let mut lines = 0;
    api.pull_image("hello-world", "latest", |s| {
        assert!(s.error.is_none(), "{:?}", s.error);
        tracker.update(s.id.as_deref(), s.status.as_deref(), s.current, s.total);
        lines += 1;
        true
    })
    .await
    .unwrap();
    let p = tracker.progress();
    assert!(lines > 0 && p.done && p.percent == Some(100.0), "{p:?} (줄 {lines})");
    let (rows, _) = api.list_images().await.unwrap();
    assert!(rows.iter().any(|i| i.repo == "hello-world"));

    // 없는 이미지는 스트림 중간 오류 또는 요청 오류로 알린다.
    let mut engine_err = None;
    let r = api.pull_image("gorae-e2e-does-not-exist", "nope", |s| {
        engine_err = engine_err.take().or(s.error);
        true
    }).await;
    let msg = r.err().map(|e| e.message).or(engine_err).expect("없는 이미지는 오류여야 함");
    assert!(!msg.is_empty());

    // compose 라벨이 붙은 컨테이너 2개: 목록의 project/service/port_links, run 명령
    let _ = cli(&["pull", "-q", "alpine"]).await;
    cli(&[
        "run", "-d", "--name", "gorae-e2e-c1", "--label", "com.docker.compose.project=gorae-e2e-proj", "--label", "com.docker.compose.service=web",
        "-p", "18081:8080", "-e", "FOO=bar baz", "-e", "DB_PASSWORD=hunter2", "-v", "gorae-e2e-vol:/data:ro", "--restart", "unless-stopped", "alpine", "sleep", "300",
    ])
    .await;
    cli(&["run", "-d", "--name", "gorae-e2e-c2", "--label", "com.docker.compose.project=gorae-e2e-proj", "--label", "com.docker.compose.service=db", "alpine", "sleep", "300"]).await;
    let rows = api.list_containers().await.unwrap();
    let c1 = rows.iter().find(|c| c.name == "gorae-e2e-c1").unwrap();
    assert_eq!(c1.project.as_deref(), Some("gorae-e2e-proj"));
    assert_eq!(c1.service.as_deref(), Some("web"));
    assert_eq!(c1.port_links, vec![18081]);
    let c2 = rows.iter().find(|c| c.name == "gorae-e2e-c2").unwrap();
    assert!(c2.port_links.is_empty());

    let cmd = api.inspect("gorae-e2e-c1").await.unwrap().run_command;
    assert!(cmd.starts_with("docker run -d --name gorae-e2e-c1 --restart unless-stopped"), "{cmd}");
    assert!(cmd.contains("-p 18081:8080"), "{cmd}");
    assert!(cmd.contains("-v gorae-e2e-vol:/data:ro"), "{cmd}");
    assert!(cmd.contains("\"FOO=bar baz\""), "{cmd}");
    assert!(cmd.contains("DB_PASSWORD=<비밀값>") && !cmd.contains("hunter2"), "{cmd}");
    assert!(!cmd.contains("PATH="), "이미지 기본 환경 변수는 빠져야 함: {cmd}");
    assert!(cmd.ends_with(" alpine"), "{cmd}");

    // 실행 중인 컨테이너는 force 없이는 지워지지 않고, 이유가 한국어로 나온다.
    let err = api.remove_container("gorae-e2e-c1", false).await.unwrap_err();
    assert!(friendly_remove_error(&err.message).contains("정지하고 삭제"), "{err}");

    // 프로젝트 단위 동작
    api.project_action("gorae-e2e-proj", "stop").await.unwrap();
    for n in ["gorae-e2e-c1", "gorae-e2e-c2"] {
        assert_ne!(api.inspect(n).await.unwrap().state.kind, StateKind::Running, "{n}");
    }
    api.project_action("gorae-e2e-proj", "start").await.unwrap();
    for n in ["gorae-e2e-c1", "gorae-e2e-c2"] {
        assert_eq!(api.inspect(n).await.unwrap().state.kind, StateKind::Running, "{n}");
    }
    assert!(api.project_action("gorae-e2e-nope", "start").await.is_err());
    assert!(api.project_action("gorae-e2e-proj", "explode").await.is_err());
    api.project_action("gorae-e2e-proj", "remove").await.unwrap();
    let rows = api.list_containers().await.unwrap();
    assert!(rows.iter().all(|c| !c.name.starts_with("gorae-e2e-")));

    // 이미지 삭제: 컨테이너가 쓰는 이미지는 거절, 컨테이너를 지우면 삭제
    cli(&["create", "--name", "gorae-e2e-c3", "alpine", "true"]).await;
    cli(&["commit", "gorae-e2e-c3", "gorae-e2e-uniq:1"]).await;
    cli(&["rm", "-f", "gorae-e2e-c3"]).await;
    cli(&["create", "--name", "gorae-e2e-c3", "gorae-e2e-uniq:1", "true"]).await;
    let err = api.remove_image("gorae-e2e-uniq:1", false).await.unwrap_err();
    assert!(friendly_remove_error(&err.message).contains("먼저 삭제"), "{err}");
    api.remove_container("gorae-e2e-c3", false).await.unwrap();
    api.remove_image("gorae-e2e-uniq:1", false).await.unwrap();
    let (rows, _) = api.list_images().await.unwrap();
    assert!(rows.iter().all(|i| i.repo != "gorae-e2e-uniq"));

    // 태그 없는 이미지 정리: 이미 있던 dangling 이미지는 건드리지 않도록, 없을 때만 확인한다.
    let (rows, _) = api.list_images().await.unwrap();
    if rows.iter().all(|i| i.repo != "<none>") {
        cli(&["create", "--name", "gorae-e2e-c3", "alpine", "true"]).await;
        cli(&["commit", "gorae-e2e-c3", "gorae-e2e-dang:1"]).await;
        cli(&["commit", "gorae-e2e-c3", "gorae-e2e-dang:1"]).await; // 같은 태그를 다시 붙이면 앞의 것이 <none>이 된다
        cli(&["rm", "-f", "gorae-e2e-c3"]).await;
        let (rows, _) = api.list_images().await.unwrap();
        assert!(rows.iter().any(|i| i.repo == "<none>"), "dangling 이미지가 생겨야 함");
        api.prune_dangling_images().await.unwrap();
        let (rows, _) = api.list_images().await.unwrap();
        assert!(rows.iter().all(|i| i.repo != "<none>"), "정리 뒤에는 없어야 함");
    } else {
        eprintln!("이미 있는 <none> 이미지를 지우지 않으려고 prune 시험을 건너뜀");
    }

    wipe().await;
    let _ = wsl::exec("/usr/bin/docker", ["volume", "rm", "gorae-e2e-vol"]).await;
    engine.stop().await.expect("엔진 중지");
}

#[tokio::test]
#[ignore = "WSL과 gorae 배포판 필요"]
async fn volumes_list_remove_and_prune() {
    use gorae::docker::pull::friendly_remove_error;

    async fn wipe() {
        let _ = wsl::exec("/usr/bin/docker", ["rm", "-f", "gorae-e2e-v1", "gorae-e2e-v2"]).await;
        let _ = wsl::exec("/usr/bin/docker", ["volume", "rm", "-f", "gorae-e2e-named", "gorae-e2e-unused"]).await;
    }
    let d = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        async move { wsl::exec("/usr/bin/docker", args).await.expect("docker 실행") }
    };

    let engine = Engine::new(test_config());
    engine.start().await.expect("엔진 시작");
    let api = DockerApi::connect(PORT).unwrap();
    wipe().await;
    let _ = d(&["pull", "-q", "alpine"]).await;

    // 이름 있는 볼륨 + 그것을 쓰는 (중지된) 컨테이너, 익명 볼륨 컨테이너, 아무도 안 쓰는 이름 있는 볼륨
    assert!(d(&["create", "--name", "gorae-e2e-v1", "-v", "gorae-e2e-named:/data", "alpine"]).await.success());
    assert!(d(&["create", "--name", "gorae-e2e-v2", "-v", "/anon", "alpine"]).await.success());
    assert!(d(&["volume", "create", "gorae-e2e-unused"]).await.success());

    let rows = api.list_volumes().await.unwrap();
    let named = rows.iter().find(|v| v.name == "gorae-e2e-named").expect("이름 있는 볼륨");
    assert_eq!(named.used_by, vec!["gorae-e2e-v1".to_string()]);
    assert!(!named.anonymous && !named.created.is_empty(), "{named:?}");
    let unused = rows.iter().find(|v| v.name == "gorae-e2e-unused").unwrap();
    assert!(unused.used_by.is_empty());
    let anon = rows.iter().find(|v| v.used_by == vec!["gorae-e2e-v2".to_string()]).expect("익명 볼륨");
    assert!(anon.anonymous);
    let anon_name = anon.name.clone();

    // 쓰는 컨테이너가 있으면 거부하고 안내 문구로 바뀐다.
    let e = api.remove_volume("gorae-e2e-named").await.expect_err("사용 중인 볼륨은 삭제 거부");
    assert!(friendly_remove_error(&e.message).contains("컨테이너를 먼저 삭제"), "{}", e.message);

    // 정리: 이름 있는 볼륨(미사용 포함)은 남아야 한다. 미사용 익명 볼륨이 원래 있으면(사용자 데이터일 수 있음) 정리는 건너뛴다.
    d(&["rm", "-f", "gorae-e2e-v2"]).await; // 컨테이너만 지움(익명 볼륨은 남음)
    let before = api.list_volumes().await.unwrap();
    let stray: Vec<_> = before.iter().filter(|v| v.anonymous && v.used_by.is_empty()).map(|v| v.name.clone()).collect();
    if stray.len() == 1 {
        let (deleted, _) = api.prune_anonymous_volumes().await.unwrap();
        assert_eq!(deleted, stray, "방금 만든 익명 볼륨만 정리");
        let after = api.list_volumes().await.unwrap();
        assert!(after.iter().any(|v| v.name == "gorae-e2e-unused"), "이름 있는 볼륨은 유지");
    } else {
        eprintln!("건너뜀: 미사용 익명 볼륨이 {}개라 정리 시험은 생략", stray.len());
    }

    // 컨테이너를 지운 뒤에는 삭제된다. (정리 시험을 건너뛴 경우를 위해 익명 볼륨도 직접 지운다)
    let _ = api.remove_volume(&anon_name).await;
    d(&["rm", "-f", "gorae-e2e-v1"]).await;
    api.remove_volume("gorae-e2e-named").await.unwrap();
    api.remove_volume("gorae-e2e-unused").await.unwrap();
    let rows = api.list_volumes().await.unwrap();
    assert!(!rows.iter().any(|v| v.name.starts_with("gorae-e2e-")));

    wipe().await;
    engine.stop().await.expect("엔진 중지");
}
