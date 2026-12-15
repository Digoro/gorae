//! Docker 연동: 터미널의 `docker` 명령이 Gorae 엔진을 쓰게 한다. 전부 사용자 단위(관리자 권한 불필요)이고 되돌릴 수 있다.
//!
//! 켜면 하는 일
//! 1. 사용자 환경 변수 `DOCKER_HOST=tcp://127.0.0.1:<포트>`
//! 2. 사용자 PATH에 CLI 폴더(`docker.exe`가 있는 곳) 추가
//! 3. docker context `gorae` 생성 + 현재 context로 지정(`config.json`의 `currentContext`)
//! 4. `config.json`의 `cliPluginsExtraDirs`에 `cli-plugins` 폴더 추가(buildx, compose를 찾게 함)
//! 5. Docker Desktop 잔여 설정 정리: 도우미(`docker-credential-<store>.exe`)가 없는 `credsStore`를 제거
//!    (남아 있으면 `docker pull`이 "error getting credentials"로 실패한다)
//!
//! 바꾸기 전에 `config.json.bak`을 한 번만 만들고(이미 있으면 덮어쓰지 않는다), 바꾼 항목의 이전 값은
//! `%APPDATA%\gorae\integration.json`에 기록한다. 끄면 우리가 바꾼 항목만 이전 값으로 돌린다
//! (사용자가 그 사이에 `config.json`에 추가한 다른 설정은 건드리지 않는다).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::registry::{self, Kind};

pub const CONTEXT_NAME: &str = "gorae";
const ENV_SUBKEY: &str = "Environment";

/// 어디를 바꿀지. 앱은 `Env::system()`을 쓰고, 테스트는 임시 값으로 바꿔 끼운다.
#[derive(Debug, Clone)]
pub struct Env {
    /// `docker.exe`가 있는 폴더. 그 안의 `cli-plugins\`에 buildx, compose가 있다.
    pub cli_dir: PathBuf,
    /// docker 설정 폴더(`DOCKER_CONFIG` 또는 `~\.docker`)
    pub docker_config_dir: PathBuf,
    /// 이전 값을 적어 두는 파일
    pub state_file: PathBuf,
    /// 사용자 환경 변수 이름(테스트에서만 다르게 쓴다)
    pub host_var: String,
    pub path_var: String,
}

impl Env {
    pub fn system() -> Self {
        Self {
            cli_dir: crate::config::paths::cli_dir(),
            docker_config_dir: crate::config::paths::docker_config_dir(),
            state_file: crate::config::paths::integration_state(),
            host_var: "DOCKER_HOST".into(),
            path_var: "Path".into(),
        }
    }
    fn docker_exe(&self) -> PathBuf {
        self.cli_dir.join("docker.exe")
    }
    fn plugins_dir(&self) -> PathBuf {
        self.cli_dir.join("cli-plugins")
    }
    fn config_json(&self) -> PathBuf {
        self.docker_config_dir.join("config.json")
    }
    fn config_backup(&self) -> PathBuf {
        self.docker_config_dir.join("config.json.bak")
    }
}

pub fn docker_host_value(port: u16) -> String {
    format!("tcp://127.0.0.1:{port}")
}

// ---------------------------------------------------------------------------
// 순수 함수: PATH와 config.json 편집 (단위 테스트 대상)

fn norm(p: &str) -> String {
    p.trim().trim_end_matches(['\\', '/']).to_lowercase()
}

pub fn path_contains(path: &str, dir: &str) -> bool {
    path.split(';').any(|e| norm(e) == norm(dir))
}

/// PATH 끝에 `dir`을 더한다. 이미 있으면 그대로.
pub fn path_add(path: &str, dir: &str) -> String {
    if path_contains(path, dir) {
        path.to_string()
    } else if path.trim().is_empty() {
        dir.to_string()
    } else {
        format!("{};{}", path.trim_end_matches(';'), dir)
    }
}

/// PATH에서 `dir`만 뺀다. 나머지 항목은 순서와 빈 항목까지 그대로 둔다.
pub fn path_remove(path: &str, dir: &str) -> String {
    path.split(';').filter(|e| norm(e) != norm(dir)).collect::<Vec<_>>().join(";")
}

/// 연동을 켜기 전 값. 끌 때 이 값으로 돌린다. 한 번 기록하면 다시 켜도 덮어쓰지 않는다(우리가 바꾼 값을 "이전 값"으로 오인하지 않도록).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub prev_current_context: Option<String>,
    pub prev_creds_store: Option<String>,
    /// 켜기 전부터 사용자가 `DOCKER_HOST`를 다른 값으로 두고 있었다면 그 값
    pub prev_docker_host: Option<String>,
    /// PATH에 우리가 직접 더했는지(이미 있었다면 끌 때 빼지 않는다)
    pub added_to_path: bool,
}

/// `config.json`(JSON 값)을 연동 상태로 고친다. 기록해 둘 이전 값은 `state`에 채운다.
pub fn patch_config(cfg: &mut Value, plugins_dir: &str, helper_exists: &dyn Fn(&str) -> bool, state: &mut State, first_time: bool) {
    if !cfg.is_object() {
        *cfg = Value::Object(Map::new());
    }
    let obj = cfg.as_object_mut().expect("object");

    // currentContext
    let cur = obj.get("currentContext").and_then(Value::as_str).map(str::to_string);
    if first_time && cur.as_deref() != Some(CONTEXT_NAME) {
        state.prev_current_context = cur;
    }
    obj.insert("currentContext".into(), json!(CONTEXT_NAME));

    // credsStore: 도우미가 없으면 제거
    if let Some(store) = obj.get("credsStore").and_then(Value::as_str).map(str::to_string) {
        if !helper_exists(&store) {
            if first_time {
                state.prev_creds_store = Some(store);
            }
            obj.remove("credsStore");
        }
    }

    // cliPluginsExtraDirs
    let dirs = obj.entry("cliPluginsExtraDirs").or_insert_with(|| json!([]));
    if let Some(arr) = dirs.as_array_mut() {
        if !arr.iter().filter_map(Value::as_str).any(|d| norm(d) == norm(plugins_dir)) {
            arr.push(json!(plugins_dir));
        }
    }
}

/// `patch_config`로 바꾼 항목만 되돌린다.
pub fn unpatch_config(cfg: &mut Value, plugins_dir: &str, state: &State) {
    let Some(obj) = cfg.as_object_mut() else { return };

    if obj.get("currentContext").and_then(Value::as_str) == Some(CONTEXT_NAME) {
        match &state.prev_current_context {
            Some(prev) => {
                obj.insert("currentContext".into(), json!(prev));
            }
            None => {
                obj.remove("currentContext");
            }
        }
    }
    if let Some(store) = &state.prev_creds_store {
        obj.entry("credsStore").or_insert_with(|| json!(store));
    }
    if let Some(arr) = obj.get_mut("cliPluginsExtraDirs").and_then(Value::as_array_mut) {
        arr.retain(|d| d.as_str().is_none_or(|d| norm(d) != norm(plugins_dir)));
        if arr.is_empty() {
            obj.remove("cliPluginsExtraDirs");
        }
    }
}

// ---------------------------------------------------------------------------
// 상태 조회

/// 화면에 보여 줄 연동 상태.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Status {
    /// 번들된 docker.exe가 있는지(없으면 켤 수 없다)
    pub cli_available: bool,
    pub cli_dir: String,
    pub docker_host: bool,
    pub docker_host_value: String,
    pub path: bool,
    pub context: bool,
    pub plugins: bool,
    /// `config.json.bak`이 있는지(Docker Desktop 등 기존 설정 백업)
    pub backup: bool,
    /// 모두 켜져 있는지
    pub enabled: bool,
}

fn read_config(env: &Env) -> Value {
    std::fs::read_to_string(env.config_json())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| Value::Object(Map::new()))
}

pub fn status(env: &Env, port: u16) -> Status {
    let want_host = docker_host_value(port);
    let host = registry::get(ENV_SUBKEY, &env.host_var).map(|(v, _)| v);
    let path_ok = registry::get(ENV_SUBKEY, &env.path_var).is_some_and(|(v, _)| path_contains(&v, &env.cli_dir.display().to_string()));
    let cfg = read_config(env);
    let context = cfg.get("currentContext").and_then(Value::as_str) == Some(CONTEXT_NAME);
    let plugins_dir = env.plugins_dir().display().to_string();
    let plugins = cfg
        .get("cliPluginsExtraDirs")
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().filter_map(Value::as_str).any(|d| norm(d) == norm(&plugins_dir)));
    let docker_host = host.as_deref() == Some(want_host.as_str());
    Status {
        cli_available: env.docker_exe().is_file(),
        cli_dir: env.cli_dir.display().to_string(),
        docker_host,
        docker_host_value: want_host,
        path: path_ok,
        context,
        plugins,
        backup: env.config_backup().is_file(),
        enabled: docker_host && path_ok && context && plugins,
    }
}

// ---------------------------------------------------------------------------
// 켜기/끄기

fn load_state(env: &Env) -> Option<State> {
    std::fs::read_to_string(&env.state_file).ok().and_then(|t| serde_json::from_str(&t).ok())
}

fn save_state(env: &Env, st: &State) -> Result<(), String> {
    if let Some(d) = env.state_file.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let text = serde_json::to_string_pretty(st).map_err(|e| e.to_string())?;
    std::fs::write(&env.state_file, text).map_err(|e| format!("{}: {e}", env.state_file.display()))
}

fn write_config(env: &Env, cfg: &Value) -> Result<(), String> {
    std::fs::create_dir_all(&env.docker_config_dir).map_err(|e| format!("{}: {e}", env.docker_config_dir.display()))?;
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let tmp = env.docker_config_dir.join("config.json.gorae-tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, env.config_json()).map_err(|e| format!("{}: {e}", env.config_json().display()))
}

/// 번들된 docker.exe로 context 명령을 실행한다. 사용자 환경(DOCKER_HOST 등)에 영향받지 않게 정리한다.
fn docker_cli(env: &Env, args: &[&str]) -> Result<std::process::Output, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new(env.docker_exe())
        .args(args)
        .env("DOCKER_CONFIG", &env.docker_config_dir)
        .env_remove("DOCKER_HOST")
        .env_remove("DOCKER_CONTEXT")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("{}: {e}", env.docker_exe().display()))
}

fn ensure_ok(out: std::process::Output, what: &str) -> Result<(), String> {
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("{what} 실패: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// `credsStore` 값에 해당하는 도우미 실행 파일이 PATH 어딘가에 있는지.
fn credential_helper_exists(store: &str) -> bool {
    let exe = format!("docker-credential-{store}.exe");
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|d| d.join(&exe).is_file())
}

/// 환경 변수 변경을 실행 중인 탐색기 등에 알린다(새로 여는 터미널이 바뀐 값을 받게 한다).
fn broadcast_env_change() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
    let param: Vec<u16> = "Environment".encode_utf16().chain(std::iter::once(0)).collect();
    let mut result = 0usize;
    // SAFETY: param은 NUL로 끝나는 UTF-16이고 호출 동안 살아 있다. 2초 안에 응답 없는 창은 건너뛴다.
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, param.as_ptr() as isize, SMTO_ABORTIFHUNG, 2000, &mut result);
    }
}

/// 연동을 켠다. 여러 번 불러도 안전하다(이미 된 항목은 그대로).
pub fn enable(env: &Env, port: u16) -> Result<(), String> {
    if !env.docker_exe().is_file() {
        return Err(format!("docker.exe를 찾을 수 없습니다: {}", env.docker_exe().display()));
    }
    let first_time = load_state(env).is_none();
    let mut state = load_state(env).unwrap_or_default();

    // 1) 설정 백업(처음 한 번만)
    if env.config_json().is_file() && !env.config_backup().exists() {
        std::fs::copy(env.config_json(), env.config_backup()).map_err(|e| format!("config.json 백업 실패: {e}"))?;
    }

    // 2) context 만들기/갱신
    let host = docker_host_value(port);
    let host_arg = format!("host={host}");
    let exists = docker_cli(env, &["context", "inspect", CONTEXT_NAME])?.status.success();
    let verb = if exists { "update" } else { "create" };
    ensure_ok(
        docker_cli(env, &["context", verb, CONTEXT_NAME, "--description", "Gorae (WSL2)", "--docker", &host_arg])?,
        &format!("docker context {verb}"),
    )?;

    // 3) config.json
    let mut cfg = read_config(env);
    patch_config(&mut cfg, &env.plugins_dir().display().to_string(), &credential_helper_exists, &mut state, first_time);

    // 4) 환경 변수와 PATH
    let cur_host = registry::get(ENV_SUBKEY, &env.host_var).map(|(v, _)| v);
    if first_time && cur_host.as_deref().is_some_and(|h| h != host) {
        state.prev_docker_host = cur_host;
    }
    registry::set(ENV_SUBKEY, &env.host_var, Some((&host, Kind::Plain)))?;
    let (path, kind) = registry::get(ENV_SUBKEY, &env.path_var).unwrap_or_default_path();
    let cli_dir = env.cli_dir.display().to_string();
    if !path_contains(&path, &cli_dir) {
        registry::set(ENV_SUBKEY, &env.path_var, Some((&path_add(&path, &cli_dir), kind)))?;
        state.added_to_path = true;
    }

    write_config(env, &cfg)?;
    save_state(env, &state)?;
    broadcast_env_change();
    tracing::info!(host = %host, "Docker 연동을 켰습니다");
    Ok(())
}

/// 연동을 끈다. 우리가 바꾼 항목만 이전 값으로 돌린다.
pub fn disable(env: &Env) -> Result<(), String> {
    let state = load_state(env).unwrap_or_default();

    // config.json: currentContext 등을 먼저 돌려야 context를 지울 수 있다.
    if env.config_json().is_file() {
        let mut cfg = read_config(env);
        unpatch_config(&mut cfg, &env.plugins_dir().display().to_string(), &state);
        write_config(env, &cfg)?;
    }
    if env.docker_exe().is_file() {
        // 이미 없으면 실패하지만 상관없다.
        let _ = docker_cli(env, &["context", "rm", "--force", CONTEXT_NAME]);
    }

    // 환경 변수
    let host_now = registry::get(ENV_SUBKEY, &env.host_var).map(|(v, _)| v);
    if host_now.as_deref().is_some_and(|h| h.starts_with("tcp://127.0.0.1:")) {
        let prev = state.prev_docker_host.as_deref().map(|p| (p, Kind::Plain));
        registry::set(ENV_SUBKEY, &env.host_var, prev)?;
    }
    if state.added_to_path || registry::get(ENV_SUBKEY, &env.path_var).is_some_and(|(v, _)| path_contains(&v, &env.cli_dir.display().to_string())) {
        if let Some((path, kind)) = registry::get(ENV_SUBKEY, &env.path_var) {
            let cli_dir = env.cli_dir.display().to_string();
            let new = path_remove(&path, &cli_dir);
            if new.is_empty() {
                registry::set(ENV_SUBKEY, &env.path_var, None)?;
            } else {
                registry::set(ENV_SUBKEY, &env.path_var, Some((&new, kind)))?;
            }
        }
    }
    let _ = std::fs::remove_file(&env.state_file);
    broadcast_env_change();
    tracing::info!("Docker 연동을 껐습니다");
    Ok(())
}

/// 값이 없을 때 빈 PATH로 시작하게 하는 도우미.
trait OrDefaultPath {
    fn unwrap_or_default_path(self) -> (String, Kind);
}
impl OrDefaultPath for Option<(String, Kind)> {
    fn unwrap_or_default_path(self) -> (String, Kind) {
        self.unwrap_or((String::new(), Kind::Expand))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_add_is_idempotent_and_case_insensitive() {
        let p = r"C:\Windows;C:\Tools";
        let once = path_add(p, r"D:\Gorae\bin");
        assert_eq!(once, r"C:\Windows;C:\Tools;D:\Gorae\bin");
        assert_eq!(path_add(&once, r"d:\gorae\bin\"), once);
        assert_eq!(path_add("", r"D:\Gorae\bin"), r"D:\Gorae\bin");
        assert_eq!(path_add(r"C:\a;", r"D:\g"), r"C:\a;D:\g");
    }

    #[test]
    fn path_remove_keeps_everything_else() {
        let p = r"%USERPROFILE%\bin;;D:\Gorae\bin;C:\x";
        assert_eq!(path_remove(p, r"d:\gorae\bin"), r"%USERPROFILE%\bin;;C:\x");
        assert_eq!(path_remove(r"D:\Gorae\bin", r"D:\Gorae\bin"), "");
    }

    fn desktop_config() -> Value {
        json!({
            "auths": {},
            "credsStore": "desktop",
            "currentContext": "desktop-linux",
            "plugins": { "-x-cli-hints": { "enabled": "true" } },
            "features": { "hooks": "true" }
        })
    }

    #[test]
    fn patch_then_unpatch_restores_docker_desktop_config() {
        let original = desktop_config();
        let mut cfg = original.clone();
        let mut st = State::default();
        // 도우미가 없는(Docker Desktop을 지운) 상황
        patch_config(&mut cfg, r"D:\Gorae\bin\cli-plugins", &|_| false, &mut st, true);
        assert_eq!(cfg["currentContext"], "gorae");
        assert!(cfg.get("credsStore").is_none());
        assert_eq!(cfg["cliPluginsExtraDirs"], json!([r"D:\Gorae\bin\cli-plugins"]));
        assert_eq!(cfg["plugins"], original["plugins"], "다른 설정은 그대로");
        assert_eq!(st.prev_current_context.as_deref(), Some("desktop-linux"));
        assert_eq!(st.prev_creds_store.as_deref(), Some("desktop"));

        unpatch_config(&mut cfg, r"D:\Gorae\bin\cli-plugins", &st);
        assert_eq!(cfg, original);
    }

    #[test]
    fn credentials_store_kept_when_helper_exists() {
        let mut cfg = desktop_config();
        let mut st = State::default();
        patch_config(&mut cfg, r"D:\g\cli-plugins", &|s| s == "desktop", &mut st, true);
        assert_eq!(cfg["credsStore"], "desktop");
        assert_eq!(st.prev_creds_store, None);
    }

    #[test]
    fn patch_is_idempotent_and_keeps_first_previous_values() {
        let mut cfg = desktop_config();
        let mut st = State::default();
        patch_config(&mut cfg, r"D:\g\cli-plugins", &|_| false, &mut st, true);
        let after_first = cfg.clone();
        let st_first = st.clone();
        // 두 번째: 이미 gorae이므로 이전 값을 덮어쓰지 않는다
        patch_config(&mut cfg, r"D:\g\cli-plugins", &|_| false, &mut st, false);
        assert_eq!(cfg, after_first);
        assert_eq!(st, st_first);
    }

    #[test]
    fn unpatch_leaves_user_changes_made_in_between() {
        let mut cfg = desktop_config();
        let mut st = State::default();
        patch_config(&mut cfg, r"D:\g\cli-plugins", &|_| false, &mut st, true);
        cfg["auths"] = json!({"registry.example.com": {"auth": "xyz"}});
        cfg["cliPluginsExtraDirs"].as_array_mut().unwrap().push(json!(r"E:\other"));
        unpatch_config(&mut cfg, r"D:\g\cli-plugins", &st);
        assert_eq!(cfg["auths"]["registry.example.com"]["auth"], "xyz");
        assert_eq!(cfg["cliPluginsExtraDirs"], json!([r"E:\other"]));
        assert_eq!(cfg["currentContext"], "desktop-linux");
    }

    #[test]
    fn empty_config_gets_and_loses_only_our_keys() {
        let mut cfg = json!({});
        let mut st = State::default();
        patch_config(&mut cfg, r"D:\g\cli-plugins", &|_| true, &mut st, true);
        unpatch_config(&mut cfg, r"D:\g\cli-plugins", &st);
        assert_eq!(cfg, json!({}));
    }

    #[test]
    fn docker_host_value_uses_loopback_only() {
        assert_eq!(docker_host_value(2375), "tcp://127.0.0.1:2375");
    }
}
