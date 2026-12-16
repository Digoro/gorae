// Rust(src-tauri/src/docker/model.rs, app.rs)가 보내는 값과 같은 모양. 바꿀 때는 양쪽을 함께 고친다.

export type StateKind = "running" | "exited" | "failed" | "restarting" | "paused" | "created" | "dead";
export interface StateView { kind: StateKind; label: string }

export interface ContainerRow {
  id: string; short_id: string; name: string; image: string;
  state: StateView; ports: string; created: string;
  /** compose 프로젝트·서비스 이름(compose가 만든 컨테이너만) */
  project: string | null; service: string | null;
  /** 호스트에 게시된 TCP 포트(브라우저로 열 수 있는 후보) */
  port_links: number[];
}

export interface ImageRow {
  id: string; short_id: string; repo: string; tag: string;
  size: number; size_label: string; created: string; in_use: boolean;
}
export interface PullEvent { percent: number | null; status: string; done: boolean; error: string | null }
export interface VolumeRow {
  name: string; driver: string; created: string;
  /** 이 볼륨을 마운트한 컨테이너(중지된 것 포함). 비어 있으면 미사용 */
  used_by: string[];
  /** 이름 없이 만들어진 볼륨(이름이 64자리 ID) */
  anonymous: boolean;
}
export interface ImageList { rows: ImageRow[]; total_size: number; total_label: string }

export interface EnvVar { key: string; value: string; secret: boolean }
export interface MountView { kind: string; source: string; destination: string; read_only: boolean }
export interface PortView { text: string }
export interface ContainerDetail {
  id: string; short_id: string; name: string; image: string; command: string;
  restart_policy: string; created_at: string; restart_count: number; state: StateView;
  network: string; ip: string; ports: PortView[]; mounts: MountView[]; env: EnvVar[];
  /** 같은 컨테이너를 다시 만드는 docker run 한 줄(비밀 값은 가려짐) */
  run_command: string;
}

export type LogLevel = "normal" | "muted" | "warn" | "error";
export interface LogLine { time: string; text: string; stderr: boolean; level: LogLevel }
export interface LogEvent { lines: LogLine[]; ended: boolean; error: string | null }

export interface StatsView { cpu_percent: number; mem_bytes: number; mem_limit: number; net_rx: number; net_tx: number }
export interface StatsEvent { stats: StatsView | null; ended: boolean; error: string | null }

export type EngineKind = "stopped" | "starting" | "running" | "stopping" | "maintenance" | "error";
export interface EngineError { title: string; hint: string; detail: string }
export interface Engine { kind: EngineKind; progress: string; error: EngineError | null; port: number }

export interface Overview { engine_version: string; memory_bytes: number | null; app_version: string; log_dir: string }
export interface Settings {
  theme: "dark" | "light"; autostart: boolean; tray_on_close: boolean;
  data_dir: string; data_size: number | null; data_free: number | null; data_on_system_drive: boolean;
  app_version: string;
}
export interface Drive { letter: string; path: string; free: number; system: boolean }
export interface Integration {
  cli_available: boolean; cli_dir: string;
  docker_host: boolean; docker_host_value: string; path: boolean; context: boolean; plugins: boolean;
  backup: boolean; enabled: boolean;
}
export interface Network { http_proxy: string; https_proxy: string; no_proxy: string; ca_cert: string }
export interface CleanResult { before: number; after: number }

export type Route =
  | { name: "containers" }
  | { name: "images" }
  | { name: "volumes" }
  | { name: "settings" }
  | { name: "detail"; id: string };