//! Gorae: Windows용 경량 Docker Engine 관리 앱.
//!
//! 바이너리(main.rs)와 통합 테스트·예제가 함께 쓰도록 모듈을 라이브러리로 둔다.

pub mod app;
pub mod autostart;
pub mod cli;
pub mod config;
pub mod diagnostics;
pub mod docker;
pub mod drives;
pub mod engine;
pub mod integration;
pub mod logging;
pub mod registry;
