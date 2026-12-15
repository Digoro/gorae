//! 번들된 docker.exe로 Docker 연동 켜기/끄기를 실제로 해 보는 테스트. 기본 실행에서는 건너뛴다.
//!   scripts\fetch-docker-cli.ps1 로 dist\cli 를 만든 뒤:
//!   cargo test --test integration_e2e -- --ignored --test-threads=1
//! 사용자의 실제 docker 설정과 환경 변수는 건드리지 않는다: 임시 docker 설정 폴더와 임시 이름의 환경 변수 값을 쓰고 끝나면 지운다.

use std::path::PathBuf;

use gorae::integration::{self, Env};
use serde_json::{Value, json};

fn cli_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("dist").join("cli")
}

fn docker(env: &Env, args: &[&str]) -> String {
    let out = std::process::Command::new(env.cli_dir.join("docker.exe"))
        .args(args)
        .env("DOCKER_CONFIG", &env.docker_config_dir)
        .env_remove("DOCKER_HOST")
        .env_remove("DOCKER_CONTEXT")
        .output()
        .unwrap();
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

#[test]
#[ignore = "dist\\cli\\docker.exe 필요"]
fn enable_then_disable_restores_everything() {
    assert!(cli_dir().join("docker.exe").is_file(), "scripts\\fetch-docker-cli.ps1 을 먼저 실행하세요");
    let tmp = std::env::temp_dir().join(format!("gorae-integration-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let cfg_dir = tmp.join("docker");
    std::fs::create_dir_all(&cfg_dir).unwrap();
    // Docker Desktop이 남긴 설정을 흉내 낸다. 도우미(docker-credential-gorae-test)는 어디에도 없다.
    let original: Value = json!({
        "auths": {},
        "credsStore": "gorae-test",
        "currentContext": "desktop-linux",
        "plugins": { "-x-cli-hints": { "enabled": "true" } }
    });
    std::fs::write(cfg_dir.join("config.json"), serde_json::to_string_pretty(&original).unwrap()).unwrap();

    let pid = std::process::id();
    let env = Env {
        cli_dir: cli_dir().canonicalize().unwrap(),
        docker_config_dir: cfg_dir.clone(),
        state_file: tmp.join("integration.json"),
        host_var: format!("GORAE_TEST_HOST_{pid}"),
        path_var: format!("GORAE_TEST_PATH_{pid}"),
    };
    // canonicalize가 붙이는 \\?\ 접두사는 PATH에 쓰지 않는다.
    let env = Env { cli_dir: PathBuf::from(env.cli_dir.display().to_string().trim_start_matches(r"\\?\")), ..env };

    integration::enable(&env, 23999).expect("켜기");
    let st = integration::status(&env, 23999);
    assert!(st.enabled && st.backup && st.cli_available, "{st:?}");

    let cfg: Value = serde_json::from_str(&std::fs::read_to_string(cfg_dir.join("config.json")).unwrap()).unwrap();
    assert_eq!(cfg["currentContext"], "gorae");
    assert!(cfg.get("credsStore").is_none(), "도우미가 없는 credsStore는 제거");
    assert_eq!(cfg["plugins"], original["plugins"]);
    // 백업은 켜기 전 원본 그대로
    let bak: Value = serde_json::from_str(&std::fs::read_to_string(cfg_dir.join("config.json.bak")).unwrap()).unwrap();
    assert_eq!(bak, original);

    // 실제 docker.exe가 context와 플러그인을 인식한다.
    let ctx = docker(&env, &["context", "ls", "--format", "{{.Name}} {{.DockerEndpoint}}"]);
    assert!(ctx.contains("gorae tcp://127.0.0.1:23999"), "{ctx}");
    let plugins = docker(&env, &["buildx", "version"]) + &docker(&env, &["compose", "version"]);
    assert!(plugins.contains("buildx") && plugins.contains("Docker Compose"), "{plugins}");

    // 한 번 더 켜도 이전 값을 잃지 않는다.
    integration::enable(&env, 23999).expect("다시 켜기");

    integration::disable(&env).expect("끄기");
    let st = integration::status(&env, 23999);
    assert!(!st.docker_host && !st.path && !st.context && !st.plugins, "{st:?}");
    let cfg: Value = serde_json::from_str(&std::fs::read_to_string(cfg_dir.join("config.json")).unwrap()).unwrap();
    assert_eq!(cfg, original, "끄면 켜기 전 설정으로 돌아간다");
    let ctx = docker(&env, &["context", "ls", "--format", "{{.Name}}"]);
    assert!(!ctx.contains("gorae"), "{ctx}");
    assert!(!env.state_file.exists());

    let _ = std::fs::remove_dir_all(&tmp);
}
