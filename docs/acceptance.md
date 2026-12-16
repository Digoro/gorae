# 인수 테스트 결과 (8단계, 2026-12-15)

환경: Windows 10 Home 22H2(개발 PC), WSL 3.0.5, Docker Desktop은 설치돼 있으나 꺼 둠, 인터넷 가능, 데이터 위치 `D:\gorae\wsl`(HDD).
설치 파일: `Gorae-Setup-0.1.0.exe`(WebView2 미포함 빌드)를 기본 경로에 사일런트 설치(`/TASKS="integrate,autostart"`)한 뒤, 레지스트리의 `DOCKER_HOST`·PATH로 "새 터미널"을 재현해 실행.

| # | 항목 | 결과 | 근거 |
|---|---|---|---|
| 1 | `docker version` client/server | 통과 | client 29.8.2 / server 29.10.2 |
| 2 | `docker run --rm hello-world` | 통과 | "Hello from Docker!" 출력, 종료 코드 0 |
| 3 | `-p 8080:80 nginx` → localhost:8080 | 통과 | `Invoke-WebRequest` HTTP 200 (브라우저가 아닌 HTTP 클라이언트로 확인) |
| 4 | Windows 폴더 바인드 마운트 | **통과(자동 변환, 개발 PC에서 확인)** | 중계가 `C:\...`를 `/mnt/c/...`로 바꿈. `-v`(역슬래시·슬래시·`:ro`), `--mount`, compose `./상대경로`, named volume·`/mnt/c` 회귀 확인. 회사 PC는 미확인 |
| 5 | Gorae 창에 이미지·컨테이너 표시 | 통과 | 창 캡처에서 컨테이너 3개·이미지 4개 표시(`docs/screenshots` 아님, 임시 캡처) |
| 6 | 창을 닫아도 엔진 유지 | 통과 | 창 닫은 뒤 `docker ps`에 컨테이너, localhost:8080 HTTP 200, WebView2 프로세스는 사라지고 gorae.exe 11 MB만 남음 |
| 7 | 재부팅 후 자동 시작 | **미확인** | PC 재부팅이 필요해 하지 않음(자동 시작 Run 키가 만들어지는 것과 `--background` 인자는 7단계에서 확인) |
| 8 | BuildKit `RUN --mount=type=cache` | 통과 | 빌드 성공(종료 코드 0) |
| 9 | `docker compose up` 2개 서비스 | 통과 | web, cache 둘 다 running |
| 10 | Docker Desktop 제거 직후 | **미확인** | Docker Desktop이 아직 설치돼 있음. 이 PC `~/.docker/config.json`에는 `credsStore: desktop`, `currentContext: desktop-linux`가 남아 있어 제거 후 재시험이 의미 있음 |
| 11 | 제거 후 PATH·환경변수·자동 시작 | 통과 | 제거 후 Run 키 없음, `DOCKER_HOST` 비어 있음, 사용자 PATH가 설치 전과 동일, 설치 폴더·제거 항목 삭제, `~/.docker/config.json`은 원래 내용 |

## 4번: 원인과 해결책
- `docker run -v C:\Users\...\test:/data` → `invalid mode: /data`. dockerd는 Linux라 `C:`의 콜론을 구분자로 읽는다.
  `--mount type=bind,source=C:\...`도 `mount path must be absolute`로 실패한다. Docker Desktop은 자체 구성요소가 이 경로를 변환해 준다.
- `-v /mnt/c/Users/이상훈/gorae-acc-test:/data`는 **동작**(한글 경로 포함, 파일 목록 확인).
- **결정 변경(2026-12-16): 자동 변환한다.** 후보 2번을 구현했다. `engine/pathfix.rs`가 중계(`engine/relay.rs`)의 클라이언트→엔진 방향에서
  `POST /containers/create` 본문의 `HostConfig.Binds`와 `Mounts[Type=bind].Source`를 `/mnt/<드라이브>/...`로 고치고 `Content-Length`를 갱신한다.
  청크 본문·Upgrade·1 MiB 초과·JSON 오류는 그대로 통과시킨다. `\\wsl$\gorae\...`는 배포판 내부 경로로 바꾼다.
- 개발 PC 실제 엔진 확인: `-v C:\...\한글 폴더:/data`, 슬래시 형태와 `:ro`(쓰기 차단 확인), `--mount`, named volume, `/mnt/c/...` 회귀, `docker compose`의 `./data/pg:/data`(컨테이너가 쓴 파일이 Windows에 보임).
- 미확인: 회사 PC(WSL 2.6.x), compose v1/v2와 구버전 API 경로(docker 29.x/compose v5만 시험).

## 크기·메모리
| 항목 | 값 |
|---|---|
| gorae.exe (opt-level z, 정식 `tauri build`) | 5.14 MB |
| gorae.exe (opt-level 3) | 8.80 MB (+71%). 실행 속도는 측정하지 않음 |
| 설치 파일, WebView2 미포함 | 83 MB |
| 설치 파일, WebView2 포함 | 365 MB |
| 창이 없을 때(비공개 메모리) | gorae.exe 1개 11 MB, 10초간 CPU 사용 0.00초 |
| 창을 열었을 때 | gorae 11 MB + WebView2 6개 192 MB (+ wsl 계열 약 40 MB) → 비공개 합계 약 245 MB |
| 창을 닫은 뒤 | 합계 약 43 MB(gorae 11 + wsl 계열 약 32). WebView2 프로세스 없음 |
| WSL VM(vmmem) | 작업 집합 약 1.1 GB 두 개가 보임. 컨테이너 3개 실행·이미지 캐시 상태이며, 2개 중 어느 것이 gorae 것인지는 구분하지 못함 |

opt-level은 "z"로 확정했다(크기 우선, 앱은 유휴 CPU 0이고 I/O 대기형).

## 발견한 문제
- `cargo build --release`만으로 만든 exe는 화면 파일이 들어가지 않아 창이 "127.0.0.1 연결 거부"를 띄운다. 설치 파일을 만들 때는 반드시 `tauri build --no-bundle`로 만든 exe를 써야 한다(README에 적음). 7단계 설치 파일의 첫 빌드가 이 문제를 가지고 있었고 이번에 발견해 다시 만들었다.

## 확인하지 못한 것
- 7번(재부팅 후 자동 시작), 10번(Docker Desktop 제거 후)
- WebView2가 없는 PC, WSL이 없는 PC에서의 설치·실행
- 대화형 설치 마법사 화면
- 외부 PC에서의 포트 접근 차단(README의 "Windows localhost만" 항목)은 직접 측정하지 않은 설계상 사실
