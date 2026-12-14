//! tracing 초기화. 파일 로그는 %LOCALAPPDATA%\gorae\logs\gorae.log.YYYY-MM-DD (일 단위, 7개 보관).

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::writer::MakeWriterExt;

/// 로깅을 시작한다. 반환된 guard가 살아 있는 동안 파일에 기록된다(프로그램 끝까지 들고 있어야 한다).
/// 기본 수준은 info, `GORAE_LOG` 환경변수로 바꿀 수 있다(예: `GORAE_LOG=gorae=debug`).
/// 디버그 빌드에서는 콘솔(stderr)에도 출력한다.
pub fn init(log_dir: &Path) -> Option<WorkerGuard> {
    let filter = EnvFilter::try_from_env("GORAE_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("gorae.log")
        .max_log_files(7)
        .build(log_dir)
        .ok();
    let builder = tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false);
    match appender {
        Some(appender) => {
            let (file, guard) = tracing_appender::non_blocking(appender);
            if cfg!(debug_assertions) {
                let _ = builder.with_writer(file.and(std::io::stderr)).try_init();
            } else {
                let _ = builder.with_writer(file).try_init();
            }
            Some(guard)
        }
        None => {
            let _ = builder.with_writer(std::io::stderr).try_init();
            None
        }
    }
}
