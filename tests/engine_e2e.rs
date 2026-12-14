//! 실제 WSL과 `gorae` 배포판이 있어야 하는 종단 간 테스트. 기본 실행에서는 건너뛴다.
//!   cargo test --test engine_e2e -- --ignored --test-threads=1
//! 개발 PC의 엔진이 꺼져 있어야 한다(같은 배포판을 쓰므로). 테스트 포트는 23750.

use std::time::Duration;

use gorae::config::Config;
use gorae::engine::{Engine, EngineConfig, EngineState, ErrorKind};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const PORT: u16 = 23750;

fn test_config() -> EngineConfig {
    let cfg = Config::load(&gorae::config::paths::config_file()).unwrap_or_default();
    let mut e = EngineConfig::from_config(&cfg);
    e.port = PORT;
    e
}

/// 중계를 거쳐 HTTP 요청을 보내고 응답 전체를 받는다.
async fn http(path: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", PORT)).await.unwrap();
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: docker\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    String::from_utf8_lossy(&buf).into_owned()
}

#[tokio::test]
#[ignore = "WSL과 gorae 배포판 필요"]
async fn start_query_halfclose_stop() {
    let engine = Engine::new(test_config());
    engine.start().await.expect("엔진 시작");
    assert_eq!(engine.state(), EngineState::Running);

    // API 조회
    let v = http("/version").await;
    assert!(v.starts_with("HTTP/1.1 200"), "{v}");
    assert!(v.contains("\"ApiVersion\""));

    // half-close: 요청을 보낸 뒤 송신만 닫아도 응답을 끝까지 받아야 한다(wslrelay가 깨뜨리던 동작).
    let mut s = TcpStream::connect(("127.0.0.1", PORT)).await.unwrap();
    s.write_all(b"GET /_ping HTTP/1.1\r\nHost: docker\r\nConnection: close\r\n\r\n").await.unwrap();
    s.shutdown().await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    assert!(gorae::engine::ping::is_ping_ok(&buf), "{}", String::from_utf8_lossy(&buf));

    // 동시 연결 20개
    let tasks: Vec<_> = (0..20).map(|_| tokio::spawn(http("/_ping"))).collect();
    for t in tasks {
        assert!(t.await.unwrap().contains("OK"));
    }

    engine.stop().await.expect("엔진 중지");
    assert_eq!(engine.state(), EngineState::Stopped);
    // 포트가 닫혔는지
    // (abort된 accept 작업이 리스너를 놓는 데 잠깐 걸릴 수 있어 짧게 재시도한다)
    let mut freed = false;
    for _ in 0..20 {
        if std::net::TcpListener::bind(("127.0.0.1", PORT)).is_ok() {
            freed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(freed, "중지 후 1초가 지나도 포트가 닫히지 않음");
}

#[tokio::test]
#[ignore = "WSL과 gorae 배포판 필요"]
async fn port_conflict_is_reported_before_dockerd() {
    let _holder = std::net::TcpListener::bind(("127.0.0.1", PORT)).unwrap();
    let engine = Engine::new(test_config());
    let err = engine.start().await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::PortInUse(PORT));
    assert!(matches!(engine.state(), EngineState::Error(_)));
}

#[test]
#[ignore = "WSL과 gorae 배포판 필요"]
fn registered_path_has_vhd() {
    let p = gorae::engine::wsl::registered_base_path().expect("gorae 배포판 등록 정보");
    assert!(p.join("ext4.vhdx").is_file(), "{}", p.display());
}

#[tokio::test]
#[ignore = "WSL과 gorae 배포판 필요"]
async fn restart_after_stop() {
    let engine = Engine::new(test_config());
    for _ in 0..2 {
        engine.start().await.expect("시작");
        assert!(http("/_ping").await.contains("OK"));
        engine.stop().await.expect("중지");
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
}
