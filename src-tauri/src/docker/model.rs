//! 화면에 보여 줄 모델과 순수 변환 함수.
//! Docker API 응답(bollard 모델)을 시안(화면)이 쓰는 형태로 바꾼다.
//! 네트워크·UI와 무관한 순수 함수라서 단위 테스트로 검증한다.

use serde::Serialize;

/// 컨테이너 상태 종류. UI는 이 값으로 색(초록/회색/빨강/노랑)을 고른다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StateKind {
    Running,
    /// 종료 코드 0
    Exited,
    /// 종료 코드가 0이 아님
    Failed,
    Restarting,
    Paused,
    Created,
    Dead,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StateView {
    pub kind: StateKind,
    /// 표시 문구. 예: `실행 중 · 2시간`, `종료됨 (0)`, `오류 종료 (137)`
    pub label: String,
}

/// 목록의 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContainerRow {
    /// 전체 ID
    pub id: String,
    /// 앞 12자
    pub short_id: String,
    pub name: String,
    pub image: String,
    pub state: StateView,
    /// `8080→80, 8443→443`, 없으면 `—`
    pub ports: String,
    /// `2시간 전`
    pub created: String,
    /// compose 프로젝트 이름(`com.docker.compose.project` 라벨). compose가 만든 컨테이너가 아니면 None
    pub project: Option<String>,
    /// compose 서비스 이름(`com.docker.compose.service` 라벨)
    pub service: Option<String>,
    /// 호스트에 게시된 TCP 포트(브라우저로 열 수 있는 후보). 작은 번호순
    pub port_links: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageRow {
    pub id: String,
    pub short_id: String,
    pub repo: String,
    pub tag: String,
    /// 바이트
    pub size: u64,
    /// `48 MB`
    pub size_label: String,
    pub created: String,
    pub in_use: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VolumeRow {
    pub name: String,
    pub driver: String,
    pub created: String,
    /// 이 볼륨을 마운트한 컨테이너 이름(중지된 것 포함). 비어 있으면 미사용
    pub used_by: Vec<String>,
    /// `docker run -v /경로`처럼 이름 없이 만들어진 볼륨(이름이 64자리 16진수)
    pub anonymous: bool,
}

/// 이름 없이 만들어진 볼륨은 이름이 64자리 16진수 ID다.
pub fn is_anonymous_volume(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnvVar {
    pub key: String,
    pub value: String,
    /// 이름에 SECRET/PASSWORD/TOKEN이 들어 있으면 true (UI가 기본으로 가린다)
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MountView {
    /// `bind` / `volume` / `tmpfs` …
    pub kind: String,
    /// bind는 호스트 경로, volume은 이름
    pub source: String,
    pub destination: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PortView {
    /// `127.0.0.1:8080 → 80/tcp`
    pub text: String,
}

/// 상세 화면(개요, 환경 변수 탭)에 필요한 값.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContainerDetail {
    pub id: String,
    pub short_id: String,
    pub name: String,
    pub image: String,
    pub command: String,
    pub restart_policy: String,
    /// `2026-12-14 12:41` (로컬 시각)
    pub created_at: String,
    pub restart_count: i64,
    pub state: StateView,
    pub network: String,
    pub ip: String,
    pub ports: Vec<PortView>,
    pub mounts: Vec<MountView>,
    pub env: Vec<EnvVar>,
    /// 같은 컨테이너를 다시 만드는 `docker run` 한 줄(비밀 환경 변수 값은 가린다)
    pub run_command: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Normal,
    /// `[notice]`, `[info]` 같은 부가 정보
    Muted,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogLine {
    /// `12:41:07` (로컬 시각). 해석하지 못하면 빈 문자열
    pub time: String,
    pub text: String,
    pub stderr: bool,
    pub level: LogLevel,
}

/// 실시간 사용량.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct StatsView {
    /// 0~100*코어 수. 시안은 `0.3%` 형태
    pub cpu_percent: f64,
    pub mem_bytes: u64,
    /// 한도(0이면 알 수 없음)
    pub mem_limit: u64,
    pub net_rx: u64,
    pub net_tx: u64,
}

// ---------------------------------------------------------------------------
// 상태

/// `Exited (137) 5 hours ago`에서 종료 코드를 뽑는다.
pub fn parse_exit_code(status: &str) -> Option<i64> {
    let start = status.find('(')? + 1;
    let end = status[start..].find(')')? + start;
    status[start..end].trim().parse().ok()
}

/// `Up 2 hours`, `Up About an hour (healthy)`, `Up 3 days` → `2시간`, `1시간`, `3일`.
pub fn parse_uptime_ko(status: &str) -> Option<String> {
    let rest = status.strip_prefix("Up ")?;
    // 괄호(healthy, Paused 등) 앞까지만
    let rest = rest.split('(').next()?.trim();
    let lower = rest.to_lowercase();
    if lower.starts_with("less than a second") || lower.contains("second") {
        return Some("방금".into());
    }
    if lower.starts_with("about an hour") {
        return Some("1시간".into());
    }
    if lower.starts_with("about a minute") || lower.starts_with("a minute") {
        return Some("1분".into());
    }
    let mut it = lower.split_whitespace();
    let n: u64 = it.next()?.parse().ok()?;
    let unit = it.next()?;
    let ko = if unit.starts_with("minute") {
        "분"
    } else if unit.starts_with("hour") {
        "시간"
    } else if unit.starts_with("day") {
        "일"
    } else if unit.starts_with("week") {
        "주"
    } else if unit.starts_with("month") {
        "개월"
    } else if unit.starts_with("year") {
        "년"
    } else {
        return None;
    };
    Some(format!("{n}{ko}"))
}

/// 목록 요약(`state` 문자열 + `status` 문자열)에서 표시 상태를 만든다.
pub fn state_view(state: &str, status: &str) -> StateView {
    match state {
        "running" => {
            let label = match parse_uptime_ko(status) {
                Some(up) => format!("실행 중 · {up}"),
                None => "실행 중".to_string(),
            };
            StateView { kind: StateKind::Running, label }
        }
        "restarting" => StateView { kind: StateKind::Restarting, label: "재시작 중…".into() },
        "paused" => StateView { kind: StateKind::Paused, label: "일시정지".into() },
        "created" => StateView { kind: StateKind::Created, label: "생성됨".into() },
        "dead" => StateView { kind: StateKind::Dead, label: "삭제 중 오류".into() },
        // exited와 알 수 없는 값
        _ => exited_view(parse_exit_code(status).unwrap_or(0)),
    }
}

/// 상세(inspect)의 `State`에서 표시 상태를 만든다.
pub fn state_view_from_inspect(status: &str, exit_code: i64, uptime_ko: Option<String>) -> StateView {
    match status {
        "running" => {
            let label = match uptime_ko {
                Some(up) => format!("실행 중 · {up}"),
                None => "실행 중".to_string(),
            };
            StateView { kind: StateKind::Running, label }
        }
        "restarting" => StateView { kind: StateKind::Restarting, label: "재시작 중…".into() },
        "paused" => StateView { kind: StateKind::Paused, label: "일시정지".into() },
        "created" => StateView { kind: StateKind::Created, label: "생성됨".into() },
        "dead" => StateView { kind: StateKind::Dead, label: "삭제 중 오류".into() },
        _ => exited_view(exit_code),
    }
}

/// 종료 코드 0은 정상 종료, 143(SIGTERM)은 `docker stop`으로 멈춘 것이라 오류로 보이지 않게 한다.
/// 137(SIGKILL)은 강제 종료나 메모리 부족일 수 있어 오류로 둔다.
fn exited_view(code: i64) -> StateView {
    if code == 0 || code == 143 {
        StateView { kind: StateKind::Exited, label: format!("종료됨 ({code})") }
    } else {
        StateView { kind: StateKind::Failed, label: format!("오류 종료 ({code})") }
    }
}

// ---------------------------------------------------------------------------
// 이름, ID, 이미지, 포트

pub fn short_id(id: &str) -> String {
    id.trim_start_matches("sha256:").chars().take(12).collect()
}

/// `/web-nginx` → `web-nginx`
pub fn container_name(names: &[String]) -> String {
    names.first().map(|n| n.trim_start_matches('/').to_string()).unwrap_or_default()
}

/// `nginx:1.27-alpine` → (`nginx`, `1.27-alpine`). 레지스트리 포트(`host:5000/app`)를 태그로 오인하지 않는다.
pub fn split_repo_tag(reference: &str) -> (String, String) {
    let last_slash = reference.rfind('/').map(|i| i + 1).unwrap_or(0);
    match reference[last_slash..].rfind(':') {
        Some(i) => {
            let at = last_slash + i;
            (reference[..at].to_string(), reference[at + 1..].to_string())
        }
        None => (reference.to_string(), "latest".to_string()),
    }
}

/// 호스트에 게시된 TCP 포트 번호(중복 제거, 오름차순). 브라우저로 열 수 있는 후보다.
pub fn published_tcp_ports(ports: &[(Option<u16>, u16, String)]) -> Vec<u16> {
    let mut v: Vec<u16> = ports.iter().filter(|(p, _, proto)| p.is_some() && (proto == "tcp" || proto.is_empty())).filter_map(|(p, _, _)| *p).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Windows `127.0.0.1`로 이어 줄 수 있는 게시 TCP 포트(중복 제거, 오름차순).
/// 입력은 (호스트 IP, 호스트 포트, 프로토콜). 호스트 IP가 비었거나 `0.0.0.0`/`::`인 것만 고른다:
/// `127.0.0.1`로 게시한 포트는 WSL 안 루프백에만 묶여 배포판 IP로는 닿지 않는다.
pub fn forwardable_ports(ports: &[(String, Option<u16>, String)]) -> Vec<u16> {
    let mut v: Vec<u16> = ports
        .iter()
        .filter(|(ip, _, proto)| matches!(ip.as_str(), "" | "0.0.0.0" | "::") && (proto == "tcp" || proto.is_empty()))
        .filter_map(|(_, p, _)| *p)
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn shell_quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=@,+%".contains(c)) {
        s.to_string()
    } else {
        format!("\"{}\"", s.replace('"', "\\\""))
    }
}

/// 컨테이너를 다시 만드는 `docker run` 한 줄. 이미지 기본 명령은 따로 적지 않는다.
/// `ports`는 (호스트 IP, 호스트 포트, `80/tcp`) 목록이다. 비밀로 판별된 환경 변수의 값은 `<비밀값>`으로 둔다.
pub fn build_run_command(
    name: &str,
    image: &str,
    restart_policy: &str,
    ports: &[(String, String, String)],
    mounts: &[MountView],
    env: &[EnvVar],
) -> String {
    let mut parts: Vec<String> = vec!["docker run -d".into()];
    if !name.is_empty() {
        parts.push(format!("--name {}", shell_quote(name)));
    }
    if !restart_policy.is_empty() && restart_policy != "no" {
        parts.push(format!("--restart {}", shell_quote(restart_policy)));
    }
    for (ip, host_port, container_port) in ports {
        let ip = if ip.is_empty() || ip == "0.0.0.0" { String::new() } else { format!("{ip}:") };
        let cp = container_port.strip_suffix("/tcp").unwrap_or(container_port);
        parts.push(format!("-p {}", shell_quote(&format!("{ip}{host_port}:{cp}"))));
    }
    for m in mounts {
        if m.kind != "bind" && m.kind != "volume" {
            continue;
        }
        let ro = if m.read_only { ":ro" } else { "" };
        parts.push(format!("-v {}", shell_quote(&format!("{}:{}{ro}", m.source, m.destination))));
    }
    for e in env {
        let value = if e.secret { "<비밀값>" } else { &e.value };
        parts.push(format!("-e {}", shell_quote(&format!("{}={value}", e.key))));
    }
    parts.push(shell_quote(image));
    parts.join(" ")
}

/// 목록의 포트 칸. 게시된 포트만 `공개→내부`로 보이고, IPv4/IPv6 중복은 한 번만 보인다.
pub fn format_ports(ports: &[(Option<u16>, u16, String)]) -> String {
    let mut out: Vec<String> = Vec::new();
    for (public, private, proto) in ports {
        let Some(public) = public else { continue };
        let mut s = format!("{public}→{private}");
        if proto != "tcp" && !proto.is_empty() {
            s.push_str(&format!("/{proto}"));
        }
        if !out.contains(&s) {
            out.push(s);
        }
    }
    if out.is_empty() { "—".to_string() } else { out.join(", ") }
}

// ---------------------------------------------------------------------------
// 크기, 시간

/// 시안 표기: `48 MB`, `1.8 GB`, `842 MB`. 십진 단위(Docker와 같은 표기).
pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1000.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.0} KB", b / KB)
    } else if b < KB * KB * KB {
        let mb = b / (KB * KB);
        if mb < 10.0 { format!("{mb:.1} MB") } else { format!("{mb:.0} MB") }
    } else {
        format!("{:.1} GB", b / (KB * KB * KB))
    }
}

/// 생성 시각을 `2시간 전`, `어제`, `3일 전`, `2주 전`, `1개월 전`으로.
pub fn relative_time_ko(created_unix: i64, now_unix: i64) -> String {
    let secs = (now_unix - created_unix).max(0);
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    if secs < 60 {
        "방금 전".into()
    } else if mins < 60 {
        format!("{mins}분 전")
    } else if hours < 24 {
        format!("{hours}시간 전")
    } else if days < 2 {
        "어제".into()
    } else if days < 14 {
        format!("{days}일 전")
    } else if days < 30 {
        format!("{}주 전", days / 7)
    } else if days < 365 {
        format!("{}개월 전", days / 30)
    } else {
        format!("{}년 전", days / 365)
    }
}

// ---------------------------------------------------------------------------
// 상세

pub fn is_secret_name(name: &str) -> bool {
    let up = name.to_uppercase();
    ["SECRET", "PASSWORD", "TOKEN"].iter().any(|w| up.contains(w))
}

/// `KEY=value` 목록을 표시용으로. 값에 `=`가 있어도 첫 `=`에서만 나눈다.
pub fn parse_env(env: &[String]) -> Vec<EnvVar> {
    env.iter()
        .map(|e| {
            let (k, v) = e.split_once('=').unwrap_or((e.as_str(), ""));
            EnvVar { key: k.to_string(), value: v.to_string(), secret: is_secret_name(k) }
        })
        .collect()
}

/// 실행 명령 한 줄. 공백이 있는 인자는 작은따옴표로 감싼다: `nginx -g 'daemon off;'`
pub fn join_command(entrypoint: &[String], cmd: &[String]) -> String {
    entrypoint
        .iter()
        .chain(cmd.iter())
        .map(|a| if a.is_empty() || a.contains([' ', '\t', ';', '"']) { format!("'{}'", a.replace('\'', "'\\''")) } else { a.clone() })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 상세의 포트 한 줄: `127.0.0.1:8080 → 80/tcp`. 호스트 IP가 비었거나 0.0.0.0이면 그대로 둔다.
pub fn format_port_binding(host_ip: &str, host_port: &str, container_port: &str) -> String {
    let ip = if host_ip.is_empty() { "0.0.0.0" } else { host_ip };
    format!("{ip}:{host_port} → {container_port}")
}

// ---------------------------------------------------------------------------
// 로그

/// 로그 한 줄의 수준. 시안 규칙: 오류(`[error]`, HTTP 5xx), 경고(`[warn]`, HTTP 4xx), 부가 정보(`[notice]`, `[info]`).
pub fn classify_log(text: &str, stderr: bool) -> LogLevel {
    let lower = text.to_lowercase();
    if lower.contains("[error]") || lower.contains("[emerg]") || lower.contains("[crit]") || lower.contains("[alert]")
        || lower.contains("fatal") || lower.contains("panic")
    {
        return LogLevel::Error;
    }
    match http_status(text) {
        Some(s) if s >= 500 => return LogLevel::Error,
        Some(s) if s >= 400 => return LogLevel::Warn,
        _ => {}
    }
    if lower.contains("[warn]") || lower.contains("warning") {
        return LogLevel::Warn;
    }
    if lower.contains("[notice]") || lower.contains("[info]") {
        return LogLevel::Muted;
    }
    if stderr && (lower.contains("error") || lower.contains("failed")) {
        return LogLevel::Error;
    }
    LogLevel::Normal
}

/// `"GET / HTTP/1.1" 200 615` 형태의 접근 로그에서 상태 코드를 뽑는다.
pub fn http_status(text: &str) -> Option<u16> {
    let idx = text.find("HTTP/")?;
    let after = &text[idx..];
    let quote = after.find('"')?;
    let rest = after[quote + 1..].trim_start();
    let code: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if code.len() == 3 { code.parse().ok() } else { None }
}

/// 타임스탬프 옵션으로 받은 줄 `2026-12-14T12:41:07.123456789Z message`를 (시각, 본문)으로 나눈다.
pub fn split_log_timestamp(line: &str) -> (Option<&str>, &str) {
    match line.split_once(' ') {
        Some((ts, rest)) if ts.len() >= 20 && ts.as_bytes().get(4) == Some(&b'-') && ts.contains('T') => (Some(ts), rest),
        _ => (None, line),
    }
}

// ---------------------------------------------------------------------------
// 사용량

/// Docker `stats`의 CPU 사용률(%). `docker stats`와 같은 식:
/// (컨테이너 CPU 증가분 / 시스템 CPU 증가분) × 온라인 코어 수 × 100
pub fn cpu_percent(total: u64, prev_total: u64, system: u64, prev_system: u64, online_cpus: u32) -> f64 {
    let cpu_delta = total.saturating_sub(prev_total) as f64;
    let sys_delta = system.saturating_sub(prev_system) as f64;
    if cpu_delta <= 0.0 || sys_delta <= 0.0 {
        return 0.0;
    }
    (cpu_delta / sys_delta) * online_cpus.max(1) as f64 * 100.0
}

/// 캐시를 뺀 메모리 사용량. cgroup v2는 `inactive_file`, v1은 `cache`를 뺀다(`docker stats`와 같은 규칙).
pub fn mem_used(usage: u64, inactive_file: Option<u64>, cache: Option<u64>) -> u64 {
    let cache = inactive_file.or(cache).unwrap_or(0);
    usage.saturating_sub(cache)
}

/// 시안 표기: `0.3%`, `12%`
pub fn format_percent(p: f64) -> String {
    if p < 10.0 { format!("{p:.1}%") } else { format!("{p:.0}%") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_code_from_status() {
        assert_eq!(parse_exit_code("Exited (137) 2 weeks ago"), Some(137));
        assert_eq!(parse_exit_code("Exited (0) 5 hours ago"), Some(0));
        assert_eq!(parse_exit_code("Up 2 hours"), None);
    }

    #[test]
    fn uptime_in_korean() {
        assert_eq!(parse_uptime_ko("Up 2 hours").as_deref(), Some("2시간"));
        assert_eq!(parse_uptime_ko("Up About an hour").as_deref(), Some("1시간"));
        assert_eq!(parse_uptime_ko("Up 3 days (healthy)").as_deref(), Some("3일"));
        assert_eq!(parse_uptime_ko("Up Less than a second").as_deref(), Some("방금"));
        assert_eq!(parse_uptime_ko("Up 45 seconds").as_deref(), Some("방금"));
        assert_eq!(parse_uptime_ko("Up 2 weeks").as_deref(), Some("2주"));
        assert_eq!(parse_uptime_ko("Exited (0) 1 hour ago"), None);
    }

    #[test]
    fn states_match_design() {
        let v = state_view("running", "Up 2 hours");
        assert_eq!((v.kind, v.label.as_str()), (StateKind::Running, "실행 중 · 2시간"));
        let v = state_view("exited", "Exited (0) 5 hours ago");
        assert_eq!((v.kind, v.label.as_str()), (StateKind::Exited, "종료됨 (0)"));
        let v = state_view("exited", "Exited (137) 2 weeks ago");
        assert_eq!((v.kind, v.label.as_str()), (StateKind::Failed, "오류 종료 (137)"));
        // docker stop(SIGTERM)은 오류가 아니다
        let v = state_view("exited", "Exited (143) 3 seconds ago");
        assert_eq!((v.kind, v.label.as_str()), (StateKind::Exited, "종료됨 (143)"));
        assert_eq!(state_view("restarting", "Restarting (1) 3 seconds ago").kind, StateKind::Restarting);
        assert_eq!(state_view("paused", "Up 1 minute (Paused)").kind, StateKind::Paused);
        assert_eq!(state_view("created", "Created").label, "생성됨");
    }

    #[test]
    fn inspect_state() {
        assert_eq!(state_view_from_inspect("exited", 1, None).label, "오류 종료 (1)");
        assert_eq!(state_view_from_inspect("running", 0, Some("5분".into())).label, "실행 중 · 5분");
    }

    #[test]
    fn ids_and_names() {
        assert_eq!(short_id("sha256:a3f9c1d2e4b7aabbccdd"), "a3f9c1d2e4b7");
        assert_eq!(short_id("7be21f09c3aa5566"), "7be21f09c3aa");
        assert_eq!(container_name(&["/web-nginx".to_string()]), "web-nginx");
        assert_eq!(container_name(&[]), "");
    }

    #[test]
    fn repo_and_tag() {
        assert_eq!(split_repo_tag("nginx:1.27-alpine"), ("nginx".into(), "1.27-alpine".into()));
        assert_eq!(split_repo_tag("nginx"), ("nginx".into(), "latest".into()));
        assert_eq!(split_repo_tag("localhost:5000/app"), ("localhost:5000/app".into(), "latest".into()));
        assert_eq!(split_repo_tag("localhost:5000/app:2"), ("localhost:5000/app".into(), "2".into()));
    }

    #[test]
    fn ports_dedupe_and_hide_unpublished() {
        let p = vec![
            (Some(8080), 80, "tcp".to_string()),
            (Some(8080), 80, "tcp".to_string()), // IPv6 중복
            (Some(53), 53, "udp".to_string()),
            (None, 443, "tcp".to_string()),
        ];
        assert_eq!(format_ports(&p), "8080→80, 53→53/udp");
        assert_eq!(format_ports(&[(None, 443, "tcp".to_string())]), "—");
        assert_eq!(format_ports(&[]), "—");
    }

    #[test]
    fn sizes() {
        assert_eq!(format_size(48_000_000), "48 MB");
        assert_eq!(format_size(8_400_000), "8.4 MB");
        assert_eq!(format_size(842_000_000), "842 MB");
        assert_eq!(format_size(1_800_000_000), "1.8 GB");
        assert_eq!(format_size(999), "999 B");
    }

    #[test]
    fn relative_times() {
        let now = 1_000_000_000;
        assert_eq!(relative_time_ko(now - 20, now), "방금 전");
        assert_eq!(relative_time_ko(now - 5 * 60, now), "5분 전");
        assert_eq!(relative_time_ko(now - 2 * 3600, now), "2시간 전");
        assert_eq!(relative_time_ko(now - 30 * 3600, now), "어제");
        assert_eq!(relative_time_ko(now - 3 * 86400, now), "3일 전");
        assert_eq!(relative_time_ko(now - 14 * 86400, now), "2주 전");
        assert_eq!(relative_time_ko(now - 21 * 86400, now), "3주 전");
        assert_eq!(relative_time_ko(now - 30 * 86400, now), "1개월 전");
        assert_eq!(relative_time_ko(now - 400 * 86400, now), "1년 전");
        // 시계가 어긋나 미래 시각이면 방금 전
        assert_eq!(relative_time_ko(now + 100, now), "방금 전");
    }

    #[test]
    fn secrets_are_flagged() {
        let env = parse_env(&[
            "NGINX_VERSION=1.27.3".into(),
            "SESSION_SECRET=a=b".into(),
            "db_password=x".into(),
            "API_TOKEN=t".into(),
            "NOEQ".into(),
        ]);
        assert!(!env[0].secret);
        assert_eq!((env[1].secret, env[1].value.as_str()), (true, "a=b"));
        assert!(env[2].secret && env[3].secret);
        assert_eq!((env[4].key.as_str(), env[4].value.as_str()), ("NOEQ", ""));
    }

    #[test]
    fn command_line_quotes_args_with_spaces() {
        let ep = vec!["nginx".to_string()];
        let cmd = vec!["-g".to_string(), "daemon off;".to_string()];
        assert_eq!(join_command(&ep, &cmd), "nginx -g 'daemon off;'");
        assert_eq!(join_command(&[], &["sh".to_string(), "-c".to_string(), "echo hi".to_string()]), "sh -c 'echo hi'");
    }

    #[test]
    fn log_levels_follow_design() {
        assert_eq!(classify_log("[error] 31#31: connect() failed (111: Connection refused)", true), LogLevel::Error);
        assert_eq!(classify_log("172.17.0.1 \"POST /api/login HTTP/1.1\" 502 157", false), LogLevel::Error);
        assert_eq!(classify_log("172.17.0.1 \"GET /favicon.ico HTTP/1.1\" 404 153", false), LogLevel::Warn);
        assert_eq!(classify_log("172.17.0.1 \"GET / HTTP/1.1\" 200 615", false), LogLevel::Normal);
        assert_eq!(classify_log("[notice] 1#1: start worker processes", true), LogLevel::Muted);
        assert_eq!(classify_log("hello", false), LogLevel::Normal);
        assert_eq!(classify_log("something failed", true), LogLevel::Error);
        assert_eq!(classify_log("something failed", false), LogLevel::Normal);
    }

    #[test]
    fn http_status_needs_a_request_line() {
        assert_eq!(http_status("\"GET / HTTP/1.1\" 200 615"), Some(200));
        assert_eq!(http_status("size 502 bytes"), None);
        assert_eq!(http_status("\"GET / HTTP/1.1\" 20 6"), None);
    }

    #[test]
    fn log_timestamp_split() {
        let (ts, rest) = split_log_timestamp("2026-12-14T12:41:07.123456789Z hello world");
        assert_eq!((ts, rest), (Some("2026-12-14T12:41:07.123456789Z"), "hello world"));
        assert_eq!(split_log_timestamp("no timestamp here"), (None, "no timestamp here"));
    }

    #[test]
    fn cpu_and_memory() {
        // 코어 4개, 컨테이너가 시스템 증가분의 1%를 썼다면 4%
        let p = cpu_percent(1_100, 1_000, 20_000, 10_000, 4);
        assert!((p - 4.0).abs() < 1e-9, "{p}");
        assert_eq!(cpu_percent(1_000, 1_000, 20_000, 10_000, 4), 0.0);
        assert_eq!(cpu_percent(900, 1_000, 20_000, 10_000, 4), 0.0);
        assert_eq!(mem_used(10_000, Some(4_000), Some(1_000)), 6_000);
        assert_eq!(mem_used(10_000, None, Some(1_000)), 9_000);
        assert_eq!(mem_used(1_000, Some(5_000), None), 0);
        assert_eq!(format_percent(0.34), "0.3%");
        assert_eq!(format_percent(12.4), "12%");
    }

    #[test]
    fn port_binding_text() {
        assert_eq!(format_port_binding("127.0.0.1", "8080", "80/tcp"), "127.0.0.1:8080 → 80/tcp");
        assert_eq!(format_port_binding("", "8080", "80/tcp"), "0.0.0.0:8080 → 80/tcp");
    }

    #[test]
    fn forwardable_ports_skip_loopback_udp_and_unpublished() {
        let p = |ip: &str, port: Option<u16>, proto: &str| (ip.to_string(), port, proto.to_string());
        let ports = vec![
            p("0.0.0.0", Some(5433), "tcp"),
            p("::", Some(5433), "tcp"),
            p("", Some(8080), "tcp"),
            p("127.0.0.1", Some(5432), "tcp"),
            p("0.0.0.0", Some(53), "udp"),
            p("0.0.0.0", None, "tcp"),
        ];
        assert_eq!(forwardable_ports(&ports), vec![5433, 8080]);
        assert!(forwardable_ports(&[]).is_empty());
    }

    #[test]
    fn published_tcp_ports_are_sorted_and_deduped() {
        let p = vec![
            (Some(8443), 443, "tcp".to_string()),
            (Some(8080), 80, "tcp".to_string()),
            (Some(8080), 80, "tcp".to_string()), // IPv6 중복
            (Some(5353), 53, "udp".to_string()),
            (None, 9000, "tcp".to_string()),
        ];
        assert_eq!(published_tcp_ports(&p), vec![8080, 8443]);
        assert!(published_tcp_ports(&[]).is_empty());
    }

    #[test]
    fn builds_run_command() {
        let mounts = vec![
            MountView { kind: "bind".into(), source: "/mnt/c/Users/me/한글 폴더".into(), destination: "/data".into(), read_only: false },
            MountView { kind: "volume".into(), source: "pgdata".into(), destination: "/var/lib/postgresql/data".into(), read_only: true },
            MountView { kind: "tmpfs".into(), source: "".into(), destination: "/tmp".into(), read_only: false },
        ];
        let env = vec![
            EnvVar { key: "MODE".into(), value: "dev".into(), secret: false },
            EnvVar { key: "DB_PASSWORD".into(), value: "hunter2".into(), secret: true },
            EnvVar { key: "MSG".into(), value: "hello world".into(), secret: false },
        ];
        let ports = vec![("0.0.0.0".to_string(), "8080".to_string(), "80/tcp".to_string()), ("127.0.0.1".to_string(), "5432".to_string(), "5432/tcp".to_string())];
        let cmd = build_run_command("web", "nginx:1.27", "unless-stopped", &ports, &mounts, &env);
        assert_eq!(
            cmd,
            "docker run -d --name web --restart unless-stopped -p 8080:80 -p 127.0.0.1:5432:5432 \
             -v \"/mnt/c/Users/me/한글 폴더:/data\" -v pgdata:/var/lib/postgresql/data:ro \
             -e MODE=dev -e \"DB_PASSWORD=<비밀값>\" -e \"MSG=hello world\" nginx:1.27"
                .replace(" \\\n             ", " ")
        );
        assert!(!cmd.contains("hunter2"));
        assert_eq!(build_run_command("", "alpine", "no", &[], &[], &[]), "docker run -d alpine");
    }

    #[test]
    fn detects_anonymous_volumes() {
        assert!(is_anonymous_volume(&"a1".repeat(32)));
        assert!(!is_anonymous_volume("pgdata"));
        assert!(!is_anonymous_volume(&"a1".repeat(31)));
        assert!(!is_anonymous_volume(&"zz".repeat(32)));
    }
}
