# 인수 테스트 결과 (8단계, 2026-12-15)

환경: Windows 10 Home 22H2(개발 PC), WSL 3.0.5, Docker Desktop은 설치돼 있으나 꺼 둠, 인터넷 가능, 데이터 위치 `D:\gorae\wsl`(HDD).
설치 파일: `Gorae-Setup-0.1.0.exe`(WebView2 미포함 빌드)를 기본 경로에 사일런트 설치(`/TASKS="integrate,autostart"`)한 뒤, 레지스트리의 `DOCKER_HOST`·PATH로 "새 터미널"을 재현해 실행.

| # | 항목 | 결과 | 근거 |
|---|---|---|---|
| 1 | `docker version` client/server | 통과 | client 29.8.2 / server 29.10.2 |
| 2 | `docker run --rm hello-world` | 통과 | "Hello from Docker!" 출력, 종료 코드 0 |
| 3 | `-p 8080:80 nginx` → localhost:8080 | 통과 | `Invoke-WebRequest` HTTP 200 (브라우저가 아닌 HTTP 클라이언트로 확인) |
| 4 | Windows 폴더 바인드 마운트 | **실패(알려진 제한, 안내로 처리)** | `C:\...` 형태는 안 되고 `/mnt/c/...`는 됨. 아래 참고 |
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
- **결정(2026-12-15): 안내만 한다.** README의 "알아 둘 제한"에 `/mnt/c/...` 사용법과 compose 주의를 적었다. 아래 2·3은 하지 않기로 했다(필요해지면 별도 단계).
- 검토한 해결 후보:
  1. 안내만(README에 `/mnt/c/...` 사용법) — 현재 상태.
  2. Gorae의 2375 중계에서 HTTP 요청 본문을 읽어 `Binds`/`Mounts.Source`의 `C:\...`를 `/mnt/c/...`로 바꾼다. CLI·compose 모두 해결되지만, 요청 파싱·Content-Length 재계산·스트림 업그레이드 처리가 필요한 큰 작업이고 오동작 위험이 있다.
  3. 배포판에 `/c` → `/mnt/c` 링크를 두어 Git Bash식 `/c/Users/...` 경로를 허용(`C:\` 형태는 여전히 안 됨).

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
