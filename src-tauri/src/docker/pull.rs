//! 이미지 받기(pull)와 삭제에 쓰는 순수 함수: 이름 나누기, 진행률 집계, 오류 문구.

use std::collections::HashMap;

use serde::Serialize;

/// `nginx`, `nginx:1.27`, `ghcr.io/org/app:tag`, `app@sha256:…` → (이름, 태그 또는 다이제스트).
/// 태그가 없으면 `latest`. 비어 있거나 공백이 있으면 오류 문구.
pub fn split_reference(input: &str) -> Result<(String, String), String> {
    let r = input.trim();
    if r.is_empty() {
        return Err("이미지 이름을 입력하세요. 예: nginx, nginx:1.27, ghcr.io/org/app:latest".into());
    }
    if r.chars().any(char::is_whitespace) {
        return Err("이미지 이름에는 공백을 넣을 수 없습니다".into());
    }
    if let Some((name, digest)) = r.split_once('@') {
        if name.is_empty() || digest.is_empty() {
            return Err(format!("이미지 이름이 올바르지 않습니다: {r}"));
        }
        return Ok((name.to_string(), digest.to_string()));
    }
    // 마지막 '/' 뒤에 ':'가 있으면 태그(호스트:포트/이름 의 포트와 구분하기 위해)
    let last_slash = r.rfind('/').map_or(0, |i| i + 1);
    match r[last_slash..].rfind(':') {
        Some(i) => {
            let (name, tag) = (&r[..last_slash + i], &r[last_slash + i + 1..]);
            if name.is_empty() || tag.is_empty() {
                return Err(format!("이미지 이름이 올바르지 않습니다: {r}"));
            }
            Ok((name.to_string(), tag.to_string()))
        }
        None => Ok((r.to_string(), "latest".to_string())),
    }
}

/// 화면으로 보내는 진행 상황.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PullProgress {
    /// 0~100. 아직 모르면 None
    pub percent: Option<f32>,
    /// `3/5 레이어 받는 중` 같은 짧은 문구
    pub status: String,
    pub done: bool,
}

#[derive(Default)]
struct Layer {
    current: i64,
    total: i64,
    finished: bool,
}

/// 엔진이 보내는 줄 단위 진행 정보를 층(layer)별로 모아 전체 진행률을 만든다.
#[derive(Default)]
pub struct PullTracker {
    layers: HashMap<String, Layer>,
    last_status: String,
    done: bool,
}

impl PullTracker {
    pub fn update(&mut self, id: Option<&str>, status: Option<&str>, current: Option<i64>, total: Option<i64>) {
        let status = status.unwrap_or("");
        if status.starts_with("Status: Downloaded newer image") || status.starts_with("Status: Image is up to date") {
            self.done = true;
        }
        let Some(id) = id.filter(|i| !i.is_empty()) else {
            if !status.is_empty() {
                self.last_status = status.to_string();
            }
            return;
        };
        let layer = self.layers.entry(id.to_string()).or_default();
        if let (Some(c), Some(t)) = (current, total) {
            if t > 0 {
                layer.current = c.min(t);
                layer.total = t;
            }
        }
        if matches!(status, "Download complete" | "Pull complete" | "Already exists" | "Extracting" | "Verifying Checksum") {
            layer.finished = true;
            if layer.total > 0 {
                layer.current = layer.total;
            }
        }
    }

    pub fn progress(&self) -> PullProgress {
        let total_layers = self.layers.len();
        let finished = self.layers.values().filter(|l| l.finished).count();
        let (cur, tot): (i64, i64) = self.layers.values().fold((0, 0), |(c, t), l| (c + l.current, t + l.total));
        let percent = if self.done {
            Some(100.0)
        } else if tot > 0 {
            Some((cur as f64 / tot as f64 * 100.0).clamp(0.0, 99.0) as f32)
        } else {
            None
        };
        let status = if self.done {
            "완료".to_string()
        } else if total_layers == 0 {
            if self.last_status.is_empty() { "준비 중".to_string() } else { self.last_status.clone() }
        } else {
            format!("{finished}/{total_layers} 레이어 받는 중")
        };
        PullProgress { percent, status, done: self.done }
    }
}

/// 이미지를 받을 때의 오류를 사용자가 할 일이 보이는 문장으로.
pub fn friendly_pull_error(msg: &str) -> String {
    let m = msg.to_lowercase();
    if m.contains("x509") || m.contains("certificate") {
        return format!("레지스트리의 인증서를 믿을 수 없습니다. 회사 네트워크라면 설정 › 네트워크에서 사내 CA 인증서를 지정하고 엔진을 다시 시작하세요.\n({msg})");
    }
    if m.contains("pull access denied") || m.contains("unauthorized") || m.contains("requested access to the resource is denied") {
        return format!("이미지를 받을 수 없습니다. 이름이 틀렸거나 로그인이 필요한 이미지입니다(레지스트리 로그인은 지원하지 않습니다).\n({msg})");
    }
    if m.contains("not found") || m.contains("manifest unknown") {
        return format!("해당 이름이나 태그의 이미지를 찾지 못했습니다. 이름과 태그를 확인하세요.\n({msg})");
    }
    if m.contains("timeout") || m.contains("no such host") || m.contains("connection refused") || m.contains("i/o timeout") {
        return format!("레지스트리에 연결하지 못했습니다. 네트워크나 프록시 설정을 확인하세요.\n({msg})");
    }
    msg.to_string()
}

/// 컨테이너·이미지 삭제 오류를 사용자가 할 일이 보이는 문장으로.
pub fn friendly_remove_error(msg: &str) -> String {
    let m = msg.to_lowercase();
    if m.contains("image is being used by running container") {
        return "이 이미지를 쓰는 컨테이너가 실행 중입니다. 컨테이너를 먼저 정지하고 삭제하세요.".into();
    }
    if m.contains("is using its referenced image") {
        return "이 이미지를 쓰는 컨테이너가 있습니다(실행 중이면 먼저 정지). 컨테이너를 먼저 삭제하세요.".into();
    }
    if m.contains("image is being used by stopped container") || m.contains("image has dependent child images") {
        return "이 이미지를 쓰는 컨테이너(정지됨)나 다른 이미지가 있습니다. 컨테이너를 먼저 삭제하세요.".into();
    }
    if m.contains("volume is in use") {
        return "이 볼륨을 쓰는 컨테이너가 있습니다(중지된 것 포함). 컨테이너를 먼저 삭제하세요.".into();
    }
    if m.contains("cannot remove a running container") || m.contains("container is running: stop the container before removing") {
        return "실행 중인 컨테이너입니다. 정지하고 삭제하세요.".into();
    }
    msg.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_references() {
        assert_eq!(split_reference("nginx").unwrap(), ("nginx".into(), "latest".into()));
        assert_eq!(split_reference(" nginx:1.27 ").unwrap(), ("nginx".into(), "1.27".into()));
        assert_eq!(split_reference("ghcr.io/org/app:tag").unwrap(), ("ghcr.io/org/app".into(), "tag".into()));
        assert_eq!(split_reference("localhost:5000/app").unwrap(), ("localhost:5000/app".into(), "latest".into()));
        assert_eq!(split_reference("localhost:5000/app:v2").unwrap(), ("localhost:5000/app".into(), "v2".into()));
        assert_eq!(split_reference("app@sha256:abc").unwrap(), ("app".into(), "sha256:abc".into()));
        assert!(split_reference("").is_err());
        assert!(split_reference("a b").is_err());
        assert!(split_reference("nginx:").is_err());
        assert!(split_reference("@sha256:x").is_err());
    }

    #[test]
    fn tracks_progress_across_layers() {
        let mut t = PullTracker::default();
        assert_eq!(t.progress().percent, None);
        t.update(None, Some("Pulling from library/nginx"), None, None);
        assert_eq!(t.progress().status, "Pulling from library/nginx");
        t.update(Some("a"), Some("Pulling fs layer"), None, None);
        t.update(Some("b"), Some("Pulling fs layer"), None, None);
        t.update(Some("c"), Some("Already exists"), None, None);
        t.update(Some("a"), Some("Downloading"), Some(50), Some(100));
        t.update(Some("b"), Some("Downloading"), Some(0), Some(300));
        let p = t.progress();
        assert_eq!(p.percent.map(|x| x.round() as i32), Some(13)); // 50/400
        assert_eq!(p.status, "1/3 레이어 받는 중");
        t.update(Some("a"), Some("Download complete"), None, None);
        t.update(Some("b"), Some("Pull complete"), None, None);
        let p = t.progress();
        assert_eq!(p.percent.map(|x| x.round() as i32), Some(99), "완료 전에는 100을 넘기지 않는다");
        assert!(!p.done);
        t.update(None, Some("Status: Downloaded newer image for nginx:latest"), None, None);
        assert_eq!(t.progress(), PullProgress { percent: Some(100.0), status: "완료".into(), done: true });
    }

    #[test]
    fn up_to_date_image_is_done() {
        let mut t = PullTracker::default();
        t.update(None, Some("Status: Image is up to date for alpine:latest"), None, None);
        assert!(t.progress().done);
    }

    #[test]
    fn explains_errors() {
        assert!(friendly_pull_error("Get \"https://r/v2/\": tls: failed to verify certificate: x509: certificate signed by unknown authority").contains("사내 CA"));
        assert!(friendly_pull_error("pull access denied for foo, repository does not exist or may require 'docker login'").contains("로그인"));
        assert!(friendly_pull_error("manifest for nginx:nope not found: manifest unknown").contains("찾지 못했습니다"));
        assert!(friendly_pull_error("dial tcp: lookup registry-1.docker.io: no such host").contains("네트워크"));
        assert_eq!(friendly_pull_error("something else"), "something else");
        assert!(friendly_remove_error("conflict: unable to delete abc (cannot be forced) - image is being used by running container 123").contains("실행 중"));
        assert!(friendly_remove_error("conflict: unable to delete abc (must be forced) - image is being used by stopped container 123").contains("먼저 삭제"));
        assert!(friendly_remove_error("cannot remove container \"x\": container is running: stop the container before removing or force remove").contains("정지하고 삭제"));
        assert!(friendly_remove_error("conflict: unable to remove repository reference \"a:1\" (must force) - container 39781c55a232 is using its referenced image 0dd60ea23f1c").contains("먼저 삭제"));
        assert!(friendly_remove_error("remove pgdata: volume is in use - [abc123]").contains("컨테이너를 먼저 삭제"));
        assert_eq!(friendly_remove_error("No such image: x"), "No such image: x");
    }
}
