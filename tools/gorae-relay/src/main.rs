//! gorae-relay: 표준입출력 ↔ 유닉스 소켓(기본 /var/run/docker.sock) 중계.
//!
//! Windows의 Gorae가 `wsl.exe --exec gorae-relay`로 띄우고 stdin/stdout으로 연결한다.
//! socat과 다른 점은 종료 규칙이다.
//!   - stdin이 끝나면(클라이언트가 송신을 닫음) 소켓의 쓰기 쪽만 닫고, 엔진 응답은 끝까지 전달한다. (half-close)
//!   - 엔진이 연결을 닫으면 stdin이 열려 있어도 바로 종료한다.
//!     wsl.exe는 프로세스가 끝나야 stdout EOF를 Windows에 알려 주므로, 이 규칙이 없으면
//!     `docker run -i`처럼 stdin을 열어 둔 클라이언트가 끝나지 않는다.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::process::exit;
use std::net::Shutdown;

const DEFAULT_SOCKET: &str = "/var/run/docker.sock";
const BUF: usize = 64 * 1024;

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| DEFAULT_SOCKET.to_string());
    let sock = match UnixStream::connect(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("gorae-relay: {path} 연결 실패: {e}");
            exit(2);
        }
    };
    let mut to_engine = sock.try_clone().expect("소켓 복제");
    let shutdown_handle = sock.try_clone().expect("소켓 복제");

    // 클라이언트 → 엔진. stdin EOF면 쓰기 쪽만 닫는다.
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        let mut buf = vec![0u8; BUF];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if to_engine.write_all(&buf[..n]).is_err() {
                        return;
                    }
                }
            }
        }
        let _ = shutdown_handle.shutdown(Shutdown::Write);
    });

    // 엔진 → 클라이언트. 엔진이 닫으면 종료한다.
    let mut from_engine = sock;
    let mut out = std::io::stdout().lock();
    let mut buf = vec![0u8; BUF];
    loop {
        match from_engine.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if out.write_all(&buf[..n]).and_then(|_| out.flush()).is_err() {
                    exit(1);
                }
            }
        }
    }
    let _ = out.flush();
    exit(0);
}
