//! 엔진 수동 검증용 실행기 (UI 없이 engine 모듈만 사용).
//!
//!   cargo run --example engine -- run [포트] [초]     엔진 시작 → 지정 시간 유지(또는 GORAE_STOP_FILE 생성 시) → 중지
//!   cargo run --example engine -- move <새 폴더>       엔진 데이터 이동
//!   cargo run --example engine -- clean               디스크 정리
//!
//! 상태 변화와 걸린 시간을 stdout에 출력한다.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gorae::config::Config;
use gorae::engine::{Engine, EngineConfig, EngineState};

#[tokio::main]
async fn main() {
    let _guard = gorae::logging::init(&gorae::config::paths::log_dir());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cfg = Config::load(&gorae::config::paths::config_file()).unwrap_or_default();
    let mut ecfg = EngineConfig::from_config(&cfg);
    let t0 = Instant::now();

    match args.first().map(String::as_str) {
        Some("run") => {
            if let Some(p) = args.get(1).and_then(|p| p.parse().ok()) {
                ecfg.port = p;
            }
            let secs: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(600);
            let engine = Engine::new(ecfg.clone());
            watch_states(&engine, t0);
            println!("start: port={} data_dir={} rootfs={}", ecfg.port, ecfg.data_dir.display(), ecfg.rootfs.display());
            match engine.start().await {
                Ok(()) => println!("[{:>6} ms] READY", t0.elapsed().as_millis()),
                Err(e) => {
                    println!("[{:>6} ms] START FAILED: {e}\n  안내: {}", t0.elapsed().as_millis(), e.hint());
                    return;
                }
            }
            let stop_file = std::env::var_os("GORAE_STOP_FILE").map(PathBuf::from);
            let deadline = Instant::now() + Duration::from_secs(secs);
            let mut rx = engine.subscribe();
            loop {
                if Instant::now() >= deadline || stop_file.as_ref().is_some_and(|f| f.exists()) {
                    break;
                }
                if matches!(*rx.borrow(), EngineState::Error(_)) {
                    break;
                }
                let _ = tokio::time::timeout(Duration::from_millis(500), rx.changed()).await;
            }
            let t = Instant::now();
            let r = engine.stop().await;
            println!("[{:>6} ms] stop: {:?} ({} ms)", t0.elapsed().as_millis(), r, t.elapsed().as_millis());
        }
        Some("move") => {
            let new_dir = PathBuf::from(args.get(1).expect("새 폴더 경로가 필요합니다"));
            let engine = Engine::new(ecfg);
            match engine.move_data(&new_dir).await {
                Ok(p) => {
                    let mut c = cfg.clone();
                    c.data_dir = Some(p.clone());
                    c.save(&gorae::config::paths::config_file()).unwrap();
                    println!("moved to {} in {} ms (설정 저장됨)", p.display(), t0.elapsed().as_millis());
                }
                Err(e) => println!("move failed: {e}\n  안내: {}", e.hint()),
            }
        }
        Some("clean") => {
            let engine = Engine::new(ecfg);
            match engine.clean_disk().await {
                Ok((b, a)) => println!("clean: {} MB -> {} MB in {} ms", b >> 20, a >> 20, t0.elapsed().as_millis()),
                Err(e) => println!("clean failed: {e}"),
            }
        }
        _ => eprintln!("사용법: engine run [포트] [초] | move <폴더> | clean"),
    }
}

fn watch_states(engine: &std::sync::Arc<Engine>, t0: Instant) {
    let mut rx = engine.subscribe();
    tokio::spawn(async move {
        loop {
            println!("[{:>6} ms] state: {:?}", t0.elapsed().as_millis(), *rx.borrow_and_update());
            if rx.changed().await.is_err() {
                break;
            }
        }
    });
}
