# Docker 연동, 프록시, CA (6단계)

터미널의 `docker` 명령이 Gorae 엔진을 쓰게 하는 설정과, 사내망에서 이미지를 받기 위한 설정.
코드: `src-tauri/src/integration.rs`, `registry.rs`, `engine/network.rs`. 화면: 설정의 "Docker 연동", "네트워크 (사내망)".

## CLI 번들
`scripts/fetch-docker-cli.ps1` → `dist\cli\{docker.exe, cli-plugins\docker-buildx.exe, cli-plugins\docker-compose.exe}`.
버전·체크섬은 스크립트와 `docs/THIRD_PARTY.md`에 고정. 앱은 `paths::cli_dir()`(= 설치 폴더의 `bin\`, 개발 중에는 `GORAE_CLI_DIR`)에서 찾는다.

## 연동 켜기 (설정 스위치, 첫 실행 화면의 체크박스)
모두 사용자 단위이고 관리자 권한이 필요 없다.

| 항목 | 내용 |
|---|---|
| `DOCKER_HOST` | 사용자 환경 변수 `tcp://127.0.0.1:<포트>` |
| PATH | 사용자 PATH 끝에 CLI 폴더 추가(이미 있으면 건드리지 않음) |
| docker context | `docker context create gorae`(번들 `docker.exe` 사용) 후 `config.json`의 `currentContext = gorae` |
| 플러그인 | `config.json`의 `cliPluginsExtraDirs`에 `cli-plugins` 폴더 추가 → `docker buildx`, `docker compose` |
| Docker Desktop 잔여 설정 | 도우미(`docker-credential-<store>.exe`)가 PATH에 없는 `credsStore`를 제거(남아 있으면 `docker pull`이 "error getting credentials"로 실패) |
| 백업 | `config.json`이 있으면 `config.json.bak`을 **한 번만** 만든다(있으면 덮어쓰지 않음) |

바꾸기 전 값은 `%APPDATA%\gorae\integration.json`에 기록한다(처음 켤 때만 기록, 다시 켜도 덮어쓰지 않음).
환경 변수를 바꾼 뒤 `WM_SETTINGCHANGE`를 보내 새로 여는 터미널이 받게 한다. 이미 열린 터미널은 새로 열어야 한다.

## 연동 끄기
우리가 바꾼 항목만 되돌린다: `currentContext`(원래 값 또는 키 삭제), 지웠던 `credsStore`, `cliPluginsExtraDirs`의 우리 항목, context `gorae`, `DOCKER_HOST`(원래 값이 있었으면 복원), PATH의 우리 항목.
켠 뒤 사용자가 `config.json`에 추가한 다른 설정은 그대로 둔다. `config.json.bak`은 지우지 않는다.

앱을 시작할 때 연동을 켜 둔 상태(`docker_integration = true`)인데 경로·포트가 달라졌으면 다시 맞춘다.

## 프록시와 사내 CA (`config.toml`의 `http_proxy`, `https_proxy`, `no_proxy`, `ca_cert`)
- **프록시**: dockerd를 `/usr/bin/env HTTP_PROXY=… HTTPS_PROXY=… NO_PROXY=… (소문자도) dockerd …`로 띄운다. 이미지 pull은 dockerd가 하므로 이것으로 충분하다. `/info`의 `HttpProxy`/`HttpsProxy`/`NoProxy`로 확인된다. 컨테이너 안의 프로세스에는 전달되지 않는다(`docker run -e`).
- **CA**: PEM 파일을 배포판의 `/usr/local/share/ca-certificates/gorae-ca.crt`로 복사하고 `update-ca-certificates`를 돌린다(`/mnt/<드라이브>/…` 경로로 읽음). 설정을 비우면 지운다. DER(.cer) 파일은 거부한다(`update-ca-certificates`가 조용히 무시하므로).
- 입력 검사: 프록시는 `http://`, `https://`, `socks5://`로 시작해야 하고 공백 불가. CA 파일이 없거나 PEM이 아니거나 UNC 경로면 저장 단계에서 거부하고, 시작할 때도 다시 확인해 오류로 알린다.
- 둘 다 dockerd 시작 때 적용되므로 저장 후 엔진을 재시작해야 한다(화면이 "지금 재시작"을 안내).
- 프록시 주소는 `wsl.exe` 명령줄로 넘어가므로 자격 증명(`user:pw@`)을 넣으면 프로세스 목록에서 보일 수 있다.

## 검증 (개발 PC, 2026-12-15)
| 항목 | 결과 |
|---|---|
| 체크섬 | 올바른 값으로 3개 확인, 잘못된 값이면 중단하고 파일 삭제 |
| 단위 테스트 | PATH 추가·제거, `config.json` 패치·복원(Docker Desktop 형태), 프록시 환경 변수, 경로 변환, PEM 검사 등 |
| e2e `integration_e2e` | 임시 docker 설정 폴더·임시 환경 변수 이름으로 켜기→(실제 `docker.exe`가 context·buildx·compose 인식)→다시 켜기→끄기→설정이 원본과 같음, 환경 변수 값 없음 |
| e2e `proxy_and_ca_are_applied_and_removed` | `/info`에 프록시 3종 표시, `/etc/ssl/certs/gorae-ca.pem` 생김(한글·공백 경로), 비우면 둘 다 사라짐, 없는 인증서 경로는 시작 오류 |
| 실제 앱·실제 사용자 설정 | 설정 스위치로 켬 → 새 터미널 환경(레지스트리 값)에서 `docker version`(서버 29.10.2), `docker ps`, `docker run alpine`(pull 포함), `docker compose up`, `docker build`(buildx) 성공 → 스위치로 끔 → `DOCKER_HOST` 없음, 사용자 PATH가 켜기 전과 완전히 같음, `config.json`이 켜기 전 원본과 같음, context 삭제 |

## 확인하지 못한 것
- Docker Desktop을 **삭제한** 상태(도우미가 실제로 없는 상태)의 `docker pull`: 개발 PC에는 설치되어 있어 `credsStore`가 유지되는 경로만 실제로 탔다. 제거 경로는 단위·e2e(없는 도우미 이름)로만 검증했고, 실제 확인은 10번 인수 테스트(Docker Desktop 제거 후)에서 한다.
- 실제 사내 프록시·TLS 가로채기 환경에서의 pull. 프록시 설정이 dockerd에 전달되는 것까지만 확인했다.
- Windows 시스템 프록시 자동 감지(PAC, WPAD)는 지원하지 않는다. 주소를 직접 입력한다.
- `docker build`/`docker run` 컨테이너 안으로의 프록시 전달(`~/.docker/config.json`의 `proxies`)은 만들지 않았다.
