//! Docker 엔진 API 클라이언트(bollard). 엔진이 연 Windows 쪽 중계 포트(127.0.0.1:<port>)로 HTTP 요청을 보낸다.
//! 변환 로직은 `model.rs`의 순수 함수를 쓰고, 여기서는 호출과 필드 꺼내기만 한다.

use std::collections::{HashMap, HashSet};
use std::fmt;

use bollard::API_DEFAULT_VERSION;
use bollard::Docker;
use bollard::container::LogOutput;
use bollard::query_parameters::{
    CreateImageOptionsBuilder, ListContainersOptionsBuilder, ListImagesOptionsBuilder, LogsOptionsBuilder,
    PruneImagesOptionsBuilder, PruneVolumesOptionsBuilder, RemoveContainerOptionsBuilder, RemoveVolumeOptionsBuilder, RemoveImageOptionsBuilder, RestartContainerOptionsBuilder,
    StatsOptionsBuilder, StopContainerOptionsBuilder,
};
use futures_util::{Stream, StreamExt};
use serde::Serialize;

use super::model::*;

/// 컨테이너를 멈출 때 SIGTERM 뒤 기다리는 시간(초). Docker 기본값과 같다.
const STOP_TIMEOUT_SECS: i32 = 10;
/// 일반 요청의 제한 시간(초). `stop`이 컨테이너 종료를 기다리므로 넉넉히 둔다.
const REQUEST_TIMEOUT_SECS: u64 = 120;

/// 사용자에게 보여 줄 Docker API 오류.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DockerError {
    pub message: String,
}

impl fmt::Display for DockerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DockerError {}

impl From<bollard::errors::Error> for DockerError {
    fn from(e: bollard::errors::Error) -> Self {
        use bollard::errors::Error::*;
        let message = match &e {
            // 엔진이 돌려준 메시지를 그대로 보여 준다(예: "No such container", "port is already allocated").
            DockerResponseServerError { message, .. } => message.clone(),
            other => other.to_string(),
        };
        Self { message }
    }
}

pub type Result<T> = std::result::Result<T, DockerError>;

/// 이미지 받기 스트림의 한 줄.
#[derive(Debug, Clone, Default)]
pub struct PullStep {
    pub id: Option<String>,
    pub status: Option<String>,
    pub current: Option<i64>,
    pub total: Option<i64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EngineVersion {
    /// `29.10.2`
    pub version: String,
    pub api_version: String,
}

#[derive(Clone)]
pub struct DockerApi {
    docker: Docker,
}

impl DockerApi {
    /// `127.0.0.1:<port>`의 중계에 연결한다. 연결은 요청할 때 맺는다(여기서는 실패하지 않는다).
    pub fn connect(port: u16) -> Result<Self> {
        Self::connect_with_timeout(port, REQUEST_TIMEOUT_SECS)
    }

    /// 이벤트·로그처럼 오래 열어 두는 스트림용. 사실상 제한 시간이 없다.
    pub fn connect_for_streams(port: u16) -> Result<Self> {
        Self::connect_with_timeout(port, 60 * 60 * 24 * 365)
    }

    fn connect_with_timeout(port: u16, timeout: u64) -> Result<Self> {
        let docker = Docker::connect_with_http(&format!("http://127.0.0.1:{port}"), timeout, API_DEFAULT_VERSION)?;
        Ok(Self { docker })
    }

    pub async fn version(&self) -> Result<EngineVersion> {
        let v = self.docker.version().await?;
        Ok(EngineVersion { version: v.version.unwrap_or_default(), api_version: v.api_version.unwrap_or_default() })
    }

    /// 실행 중인 컨테이너가 게시한, Windows localhost로 이어 줄 수 있는 TCP 포트(`forwardable_ports` 규칙).
    pub async fn forward_ports(&self) -> Result<Vec<u16>> {
        let opts = ListContainersOptionsBuilder::default().all(false).build();
        let list = self.docker.list_containers(Some(opts)).await?;
        let ports: Vec<_> = list
            .into_iter()
            .flat_map(|c| c.ports.unwrap_or_default())
            .map(|p| (p.ip.unwrap_or_default(), p.public_port, enum_str(&p.typ)))
            .collect();
        Ok(forwardable_ports(&ports))
    }

    pub async fn list_containers(&self) -> Result<Vec<ContainerRow>> {
        let opts = ListContainersOptionsBuilder::default().all(true).build();
        let list = self.docker.list_containers(Some(opts)).await?;
        let now = now_unix();
        let mut rows: Vec<ContainerRow> = list
            .into_iter()
            .map(|c| {
                let id = c.id.unwrap_or_default();
                let state = enum_str(&c.state);
                let status = c.status.unwrap_or_default();
                let ports: Vec<_> = c
                    .ports
                    .unwrap_or_default()
                    .into_iter()
                    .map(|p| (p.public_port, p.private_port, enum_str(&p.typ)))
                    .collect();
                let image = c.image.unwrap_or_default();
                let labels = c.labels.unwrap_or_default();
                ContainerRow {
                    project: labels.get("com.docker.compose.project").filter(|s| !s.is_empty()).cloned(),
                    service: labels.get("com.docker.compose.service").filter(|s| !s.is_empty()).cloned(),
                    port_links: published_tcp_ports(&ports),
                    short_id: short_id(&id),
                    name: container_name(&c.names.unwrap_or_default()),
                    // 태그가 없어진 이미지는 `sha256:...`로 오므로 짧게 줄인다.
                    image: if image.starts_with("sha256:") { short_id(&image) } else { image },
                    state: state_view(&state, &status),
                    ports: format_ports(&ports),
                    created: relative_time_ko(c.created.unwrap_or(now), now),
                    id,
                }
            })
            .collect();
        // 실행 중인 것을 위로, 그 안에서는 이름순(시안의 목록 순서와 비슷하게)
        rows.sort_by(|a, b| {
            let ra = a.state.kind != StateKind::Running;
            let rb = b.state.kind != StateKind::Running;
            ra.cmp(&rb).then_with(|| a.name.cmp(&b.name))
        });
        Ok(rows)
    }

    /// 이미지 목록과 사용량 합계(바이트). "사용 중"은 컨테이너(중지된 것 포함)가 쓰는 이미지.
    pub async fn list_images(&self) -> Result<(Vec<ImageRow>, u64)> {
        let images = self.docker.list_images(Some(ListImagesOptionsBuilder::default().build())).await?;
        let containers = self.docker.list_containers(Some(ListContainersOptionsBuilder::default().all(true).build())).await?;
        let used: HashSet<String> = containers.into_iter().filter_map(|c| c.image_id).collect();
        let now = now_unix();
        let mut total: u64 = 0;
        let mut rows = Vec::new();
        for im in images {
            let size = im.size.max(0) as u64;
            total += size;
            let in_use = used.contains(&im.id);
            let tags = if im.repo_tags.is_empty() { vec!["<none>:<none>".to_string()] } else { im.repo_tags.clone() };
            for t in tags {
                let (repo, tag) = if t == "<none>:<none>" { ("<none>".to_string(), "<none>".to_string()) } else { split_repo_tag(&t) };
                rows.push(ImageRow {
                    id: im.id.clone(),
                    short_id: short_id(&im.id),
                    repo,
                    tag,
                    size,
                    size_label: format_size(size),
                    created: relative_time_ko(im.created, now),
                    in_use,
                });
            }
        }
        rows.sort_by(|a, b| a.repo.cmp(&b.repo).then_with(|| a.tag.cmp(&b.tag)));
        Ok((rows, total))
    }

    pub async fn inspect(&self, id: &str) -> Result<ContainerDetail> {
        let c = self.docker.inspect_container(id, None).await?;
        let full_id = c.id.clone().unwrap_or_default();
        let state = c.state.clone().unwrap_or_default();
        let status = enum_str(&state.status);
        let uptime = if status == "running" { state.started_at.as_deref().and_then(started_ago_ko) } else { None };
        let cfg = c.config.clone().unwrap_or_default();
        let host = c.host_config.clone().unwrap_or_default();
        let net = c.network_settings.clone().unwrap_or_default();

        // 첫 번째 네트워크의 이름과 IP
        let (network, ip) = net
            .networks
            .as_ref()
            .and_then(|m| {
                let mut names: Vec<_> = m.keys().cloned().collect();
                names.sort();
                names.into_iter().next().map(|n| {
                    let ip = m[&n].ip_address.clone().unwrap_or_default();
                    (n, ip)
                })
            })
            .unwrap_or_default();

        let mut ports: Vec<PortView> = Vec::new();
        // (호스트 IP, 호스트 포트, `80/tcp`): run 명령을 만들 때 쓴다
        let mut bindings: Vec<(String, String, String)> = Vec::new();
        if let Some(map) = &net.ports {
            let mut keys: Vec<_> = map.keys().cloned().collect();
            keys.sort();
            for k in keys {
                for b in map[&k].clone().unwrap_or_default() {
                    let text = format_port_binding(b.host_ip.as_deref().unwrap_or(""), b.host_port.as_deref().unwrap_or(""), &k);
                    // 같은 포트를 IPv6(`::`)로도 여는 항목은 IPv4(`0.0.0.0`) 줄과 겹쳐 보이므로 한 번만 보인다.
                    let dup_v6 = b.host_ip.as_deref() == Some("::")
                        && map[&k].clone().unwrap_or_default().iter().any(|o| o.host_ip.as_deref() == Some("0.0.0.0") && o.host_port == b.host_port);
                    if !dup_v6 && !ports.iter().any(|p| p.text == text) {
                        ports.push(PortView { text });
                        bindings.push((b.host_ip.clone().unwrap_or_default(), b.host_port.clone().unwrap_or_default(), k.clone()));
                    }
                }
            }
        }

        // 이미지가 기본으로 넣는 환경 변수(PATH, NGINX_VERSION 등)는 run 명령에서 뺀다.
        let image_env: HashSet<String> = match c.image.as_deref() {
            Some(img) => self.docker.inspect_image(img, None::<bollard::query_parameters::InspectImageOptions>).await.ok().and_then(|i| i.config).and_then(|c| c.env).unwrap_or_default().into_iter().collect(),
            None => HashSet::new(),
        };
        let own_env: Vec<String> = cfg.env.clone().unwrap_or_default().into_iter().filter(|e| !image_env.contains(e)).collect();

        let mounts: Vec<MountView> = c
            .mounts
            .unwrap_or_default()
            .into_iter()
            .map(|m| {
                let kind = enum_str(&m.typ);
                let source = if kind == "volume" { m.name.clone().or(m.source.clone()).unwrap_or_default() } else { m.source.clone().unwrap_or_default() };
                MountView { kind, source, destination: m.destination.unwrap_or_default(), read_only: !m.rw.unwrap_or(true) }
            })
            .collect();

        let name = c.name.as_deref().map(|n| n.trim_start_matches('/').to_string()).unwrap_or_default();
        let restart_policy = {
            let n = enum_str(&host.restart_policy.as_ref().and_then(|p| p.name));
            if n.is_empty() { "no".to_string() } else { n }
        };
        let run_command = build_run_command(&name, cfg.image.as_deref().unwrap_or_default(), &restart_policy, &bindings, &mounts, &parse_env(&own_env));

        Ok(ContainerDetail {
            run_command,
            short_id: short_id(&full_id),
            name: c.name.as_deref().map(|n| n.trim_start_matches('/').to_string()).unwrap_or_default(),
            image: cfg.image.clone().unwrap_or_default(),
            command: join_command(&cfg.entrypoint.clone().unwrap_or_default(), &cfg.cmd.clone().unwrap_or_default()),
            restart_policy: {
                let n = enum_str(&host.restart_policy.as_ref().and_then(|p| p.name));
                if n.is_empty() { "no".to_string() } else { n }
            },
            created_at: c.created.as_ref().map(|d| local_datetime(&enum_string(d))).unwrap_or_default(),
            restart_count: c.restart_count.unwrap_or(0),
            state: state_view_from_inspect(&status, state.exit_code.unwrap_or(0), uptime),
            network,
            ip,
            ports,
            mounts,
            env: parse_env(&cfg.env.unwrap_or_default()),
            id: full_id,
        })
    }

    pub async fn start_container(&self, id: &str) -> Result<()> {
        self.docker.start_container(id, None).await?;
        Ok(())
    }

    pub async fn stop_container(&self, id: &str) -> Result<()> {
        let opts = StopContainerOptionsBuilder::default().t(STOP_TIMEOUT_SECS).build();
        self.docker.stop_container(id, Some(opts)).await?;
        Ok(())
    }

    pub async fn restart_container(&self, id: &str) -> Result<()> {
        let opts = RestartContainerOptionsBuilder::default().t(STOP_TIMEOUT_SECS).build();
        self.docker.restart_container(id, Some(opts)).await?;
        Ok(())
    }

    /// 컨테이너를 지운다. `force`면 실행 중이어도 강제로 멈추고 지운다. 익명 볼륨은 함께 지우지 않는다(데이터 보존).
    pub async fn remove_container(&self, id: &str, force: bool) -> Result<()> {
        let opts = RemoveContainerOptionsBuilder::default().force(force).v(false).build();
        self.docker.remove_container(id, Some(opts)).await?;
        Ok(())
    }

    /// 이미지를 지운다. 사용 중이면 엔진이 거절한다(`force`로 태그만 떼는 동작은 쓰지 않는다).
    pub async fn remove_image(&self, id: &str, force: bool) -> Result<()> {
        let opts = RemoveImageOptionsBuilder::default().force(force).noprune(false).build();
        self.docker.remove_image(id, Some(opts), None).await?;
        Ok(())
    }

    /// 태그가 없는 이미지(dangling)를 모두 지우고 돌려받은 바이트 수를 돌려준다.
    pub async fn prune_dangling_images(&self) -> Result<u64> {
        let filters = HashMap::from([("dangling", vec!["true"])]);
        let opts = PruneImagesOptionsBuilder::default().filters(&filters).build();
        let r = self.docker.prune_images(Some(opts)).await?;
        Ok(r.space_reclaimed.unwrap_or(0).max(0) as u64)
    }

    /// 볼륨 목록. 중지된 컨테이너를 포함해 어떤 컨테이너가 쓰는지 함께 돌려준다. 이름순.
    pub async fn list_volumes(&self) -> Result<Vec<VolumeRow>> {
        let vols = self.docker.list_volumes(None::<bollard::query_parameters::ListVolumesOptions>).await?;
        let containers = self.docker.list_containers(Some(ListContainersOptionsBuilder::default().all(true).build())).await?;
        let mut users: HashMap<String, Vec<String>> = HashMap::new();
        for c in containers {
            let name = c.names.as_ref().and_then(|n| n.first()).map(|n| n.trim_start_matches('/').to_string()).unwrap_or_default();
            for m in c.mounts.unwrap_or_default() {
                if let Some(v) = m.name {
                    let list = users.entry(v).or_default();
                    if !list.contains(&name) {
                        list.push(name.clone());
                    }
                }
            }
        }
        let now = now_unix();
        let mut rows: Vec<VolumeRow> = vols
            .volumes
            .unwrap_or_default()
            .into_iter()
            .map(|v| {
                let created = v.created_at.as_deref().and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok()).map(|d| relative_time_ko(d.timestamp(), now)).unwrap_or_default();
                let mut used_by = users.remove(&v.name).unwrap_or_default();
                used_by.sort();
                VolumeRow { anonymous: is_anonymous_volume(&v.name), name: v.name, driver: v.driver, created, used_by }
            })
            .collect();
        rows.sort_by(|a, b| a.anonymous.cmp(&b.anonymous).then_with(|| a.name.cmp(&b.name)));
        Ok(rows)
    }

    /// 볼륨을 지운다(안의 데이터도 사라진다). 쓰는 컨테이너가 있으면 엔진이 거부한다.
    pub async fn remove_volume(&self, name: &str) -> Result<()> {
        self.docker.remove_volume(name, Some(RemoveVolumeOptionsBuilder::default().force(false).build())).await?;
        Ok(())
    }

    /// 어떤 컨테이너(중지된 것 포함)도 쓰지 않는 익명 볼륨만 지운다. 이름 있는 볼륨은 건드리지 않는다.
    /// 지운 볼륨 이름들과 확보한 바이트 수를 돌려준다.
    pub async fn prune_anonymous_volumes(&self) -> Result<(Vec<String>, u64)> {
        let r = self.docker.prune_volumes(Some(PruneVolumesOptionsBuilder::default().build())).await?;
        Ok((r.volumes_deleted.unwrap_or_default(), r.space_reclaimed.unwrap_or(0).max(0) as u64))
    }

    /// compose 프로젝트의 모든 컨테이너에 같은 동작을 한다(`start` | `stop` | `restart` | `remove`).
    /// `remove`는 실행 중이어도 지운다. 하나가 실패해도 나머지는 계속하고, 실패한 것들을 모아서 오류로 알린다.
    pub async fn project_action(&self, project: &str, action: &str) -> Result<()> {
        if !matches!(action, "start" | "stop" | "restart" | "remove") {
            return Err(DockerError { message: format!("알 수 없는 동작: {action}") });
        }
        let targets: Vec<(String, String)> = self
            .list_containers()
            .await?
            .into_iter()
            .filter(|c| c.project.as_deref() == Some(project))
            .map(|c| (c.id, c.name))
            .collect();
        if targets.is_empty() {
            return Err(DockerError { message: format!("'{project}' 프로젝트의 컨테이너를 찾지 못했습니다") });
        }
        let results = futures_util::future::join_all(targets.iter().map(|(id, _)| async move {
            match action {
                "start" => self.start_container(id).await,
                "stop" => self.stop_container(id).await,
                "restart" => self.restart_container(id).await,
                _ => self.remove_container(id, true).await,
            }
        }))
        .await;
        let failed: Vec<String> = results
            .into_iter()
            .zip(&targets)
            .filter_map(|(r, (_, name))| r.err().map(|e| format!("{name}: {}", super::pull::friendly_remove_error(&e.message))))
            .collect();
        if failed.is_empty() { Ok(()) } else { Err(DockerError { message: failed.join("\n") }) }
    }

    /// 이미지를 받으면서 줄마다 `on_step`을 부른다. `on_step`이 false를 돌려주면(화면이 닫힘) 멈춘다.
    /// 엔진이 중간에 보낸 오류는 `PullStep::error`로 전달된다.
    pub async fn pull_image(&self, name: &str, tag: &str, mut on_step: impl FnMut(PullStep) -> bool) -> Result<()> {
        let opts = CreateImageOptionsBuilder::default().from_image(name).tag(tag).build();
        let mut s = self.docker.create_image(Some(opts), None, None);
        while let Some(item) = s.next().await {
            let i = item?;
            let step = PullStep {
                id: i.id,
                status: i.status,
                current: i.progress_detail.as_ref().and_then(|p| p.current),
                total: i.progress_detail.as_ref().and_then(|p| p.total),
                error: i.error_detail.and_then(|e| e.message),
            };
            if !on_step(step) {
                break;
            }
        }
        Ok(())
    }

    /// 마지막 `tail`줄부터 이어서 받는 로그 스트림. `follow`가 true면 컨테이너가 끝날 때까지 계속 온다.
    /// 한 번에 여러 줄이 올 수 있어 `LogLine`을 줄 단위로 펼쳐 준다.
    pub fn logs(&self, id: &str, tail: u32, follow: bool) -> impl Stream<Item = Result<Vec<LogLine>>> + use<> {
        let opts = LogsOptionsBuilder::default().stdout(true).stderr(true).follow(follow).timestamps(true).tail(&tail.to_string()).build();
        self.docker.logs(id, Some(opts)).map(|r| match r {
            Ok(out) => Ok(log_lines(&out)),
            Err(e) => Err(e.into()),
        })
    }

    /// 실시간 사용량 스트림(약 1초에 하나).
    pub fn stats(&self, id: &str) -> impl Stream<Item = Result<StatsView>> + use<> {
        let opts = StatsOptionsBuilder::default().stream(true).one_shot(false).build();
        self.docker.stats(id, Some(opts)).map(|r| match r {
            Ok(s) => Ok(stats_view(&s)),
            Err(e) => Err(e.into()),
        })
    }

    /// 컨테이너·이미지 변경 이벤트 스트림. 내용은 쓰지 않고 "바뀌었다"는 신호로만 쓴다.
    pub fn events(&self) -> impl Stream<Item = Result<()>> + use<> {
        let mut filters: HashMap<String, Vec<String>> = HashMap::new();
        filters.insert("type".into(), vec!["container".into(), "image".into(), "volume".into()]);
        let opts = bollard::query_parameters::EventsOptionsBuilder::default().filters(&filters).build();
        self.docker.events(Some(opts)).map(|r| r.map(|_| ()).map_err(DockerError::from))
    }
}

/// bollard의 enum/날짜 값을 직렬화한 문자열로 바꾼다. 변형 이름에 의존하지 않기 위해서다.
fn enum_string<T: Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(serde_json::Value::String(s)) => s,
        _ => String::new(),
    }
}

fn enum_str<T: Serialize>(v: &Option<T>) -> String {
    v.as_ref().map(enum_string).unwrap_or_default()
}

fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// RFC 3339 시각을 로컬 `2026-12-14 12:41`로. 해석하지 못하면 원문.
fn local_datetime(rfc3339: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(rfc3339) {
        Ok(t) => t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string(),
        Err(_) => rfc3339.to_string(),
    }
}

/// 시작한 뒤 지난 시간을 `2시간`처럼. 해석하지 못하면 None.
fn started_ago_ko(started_at: &str) -> Option<String> {
    let t = chrono::DateTime::parse_from_rfc3339(started_at).ok()?;
    let secs = (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_seconds().max(0);
    Some(uptime_ko(secs))
}

pub fn uptime_ko(secs: i64) -> String {
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    if secs < 60 {
        "방금".into()
    } else if mins < 60 {
        format!("{mins}분")
    } else if hours < 24 {
        format!("{hours}시간")
    } else if days < 14 {
        format!("{days}일")
    } else if days < 60 {
        format!("{}주", days / 7)
    } else {
        format!("{}개월", days / 30)
    }
}

fn log_lines(out: &LogOutput) -> Vec<LogLine> {
    let (bytes, stderr) = match out {
        LogOutput::StdErr { message } => (message, true),
        LogOutput::StdOut { message } | LogOutput::Console { message } => (message, false),
        LogOutput::StdIn { message } => (message, false),
    };
    String::from_utf8_lossy(bytes)
        .split('\n')
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
        .map(|line| {
            let (ts, text) = split_log_timestamp(line);
            LogLine {
                time: ts.map(log_time).unwrap_or_default(),
                level: classify_log(text, stderr),
                text: text.to_string(),
                stderr,
            }
        })
        .collect()
}

/// `2026-12-14T12:41:07.123456789Z` → 로컬 `12:41:07`
fn log_time(ts: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(ts)
        .map(|t| t.with_timezone(&chrono::Local).format("%H:%M:%S").to_string())
        .unwrap_or_default()
}

fn stats_view(s: &bollard::models::ContainerStatsResponse) -> StatsView {
    let cpu = s.cpu_stats.clone().unwrap_or_default();
    let pre = s.precpu_stats.clone().unwrap_or_default();
    let total = cpu.cpu_usage.as_ref().and_then(|u| u.total_usage).unwrap_or(0);
    let pre_total = pre.cpu_usage.as_ref().and_then(|u| u.total_usage).unwrap_or(0);
    let cpu_percent = cpu_percent(
        total,
        pre_total,
        cpu.system_cpu_usage.unwrap_or(0),
        pre.system_cpu_usage.unwrap_or(0),
        cpu.online_cpus.unwrap_or(1),
    );
    let mem = s.memory_stats.clone().unwrap_or_default();
    let stats = mem.stats.clone().unwrap_or_default();
    let (rx, tx) = s
        .networks
        .as_ref()
        .map(|n| n.values().fold((0u64, 0u64), |(r, t), v| (r + v.rx_bytes.unwrap_or(0), t + v.tx_bytes.unwrap_or(0))))
        .unwrap_or((0, 0));
    StatsView {
        cpu_percent,
        mem_bytes: mem_used(mem.usage.unwrap_or(0), stats.get("inactive_file").copied(), stats.get("cache").copied()),
        mem_limit: mem.limit.unwrap_or(0),
        net_rx: rx,
        net_tx: tx,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uptime_labels() {
        assert_eq!(uptime_ko(10), "방금");
        assert_eq!(uptime_ko(5 * 60), "5분");
        assert_eq!(uptime_ko(2 * 3600 + 5), "2시간");
        assert_eq!(uptime_ko(3 * 86400), "3일");
        assert_eq!(uptime_ko(15 * 86400), "2주");
        assert_eq!(uptime_ko(90 * 86400), "3개월");
    }

    #[test]
    fn log_chunks_split_into_lines() {
        let out = LogOutput::StdErr {
            message: "2026-12-14T12:41:07.5Z [error] boom\r\n2026-12-14T12:41:08Z second\n".as_bytes().to_vec().into(),
        };
        let lines = log_lines(&out);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "[error] boom");
        assert!(lines[0].stderr);
        assert_eq!(lines[0].level, LogLevel::Error);
        assert_eq!(lines[1].text, "second");
        assert_eq!(lines[1].time.len(), 8);
    }

    #[test]
    fn local_datetime_parses_docker_timestamps() {
        let s = local_datetime("2026-12-14T03:41:07.123456789Z");
        assert_eq!(s.len(), 16, "{s}");
        assert_eq!(local_datetime("garbage"), "garbage");
    }

    #[test]
    fn enum_strings() {
        assert_eq!(enum_str(&Some("running")), "running");
        assert_eq!(enum_str::<String>(&None), "");
    }

    #[test]
    fn server_error_message_is_kept() {
        let e: DockerError = bollard::errors::Error::DockerResponseServerError { status_code: 404, message: "No such container: x".into() }.into();
        assert_eq!(e.message, "No such container: x");
    }
}
