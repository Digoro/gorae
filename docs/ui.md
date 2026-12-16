# UI 기술: Tauri 2 + React

사용자 결정(2026-12-15): 사양의 eframe/egui 대신 Tauri + React/TypeScript를 쓰고, 시안(`docs/Gorae-design-handoff`)대로 구현한다.

## 구조
```
src-tauri/   Rust 크레이트 `gorae` (engine, config, logging 그대로) + Tauri 진입점(main.rs)
ui/          React + TypeScript + Vite + Tailwind. 토큰은 ui/src/styles.css (HANDOFF §3)
tools/gorae-relay, scripts/, rootfs/   (변경 없음)
```
- Rust 명령은 `src-tauri`에서: `cargo test --all-targets`, `cargo test --test engine_e2e -- --ignored --test-threads=1`.
- 앱 실행/빌드는 저장소 루트에서: `npm --prefix ui install` 한 번 뒤에
  `npm run tauri -- dev`, `npm run tauri -- build --no-bundle` (Tauri CLI는 `ui`의 개발 의존성).
- 폰트는 번들하지 않고 `Segoe UI`, `Malgun Gothic`, `system-ui` 폴백을 쓴다.
- CSP는 `default-src 'self'`, 원격 URL 로딩 없음. capability는 `core:default`만 연다(필요한 명령이 생길 때마다 추가).

## 0′ 단계 실측 (골격 창, 개발 PC: Windows 10 22H2, WebView2 158)
| 항목 | egui 골격(0단계) | Tauri 골격 |
|---|---|---|
| 릴리스 exe | 3.6 MB | 2.8 MB (프런트 번들 포함) |
| 프로세스 | 1 | 7 (gorae.exe + msedgewebview2 6) |
| 비공개 메모리 합계 | 약 112 MB | 약 144 MB |
| 작업 집합 합계(공유 페이지 중복 포함) | 약 67 MB | 약 313 MB (gorae.exe 25 MB) |
| 유휴 CPU | 10초에 0~16 ms | 30초에 62 ms (창을 연 직후 20초는 375 ms) |

- 비공개 메모리 기준으로는 egui보다 약 30 MB 많다. 작업 집합 합계는 WebView2 프로세스가 공유하는 페이지를 중복해 세므로 과대하다.
- 8단계에서 창을 트레이로 숨겼을 때(WebView 유지/해제)의 값을 다시 잰다.
## 4단계: 화면 구현

시안(`docs/Gorae-design-handoff`)을 React로 옮겼다. 스크린샷은 `docs/screenshots/`.

### 구조
- Rust 연결층 `src-tauri/src/app.rs`: Tauri 명령과 이벤트.
  - 이벤트: `engine-state`(엔진 상태), `docker-changed`(컨테이너·이미지가 바뀜 → 화면이 목록을 다시 읽음)
  - 명령: `get_engine`, `engine_start/stop`, `get_overview`(엔진 버전, 배포판 메모리), `list_containers`, `list_images`, `inspect_container`, `container_action`(start/stop/restart), `logs_open`/`stats_open`(채널 스트리밍, `stream_close`로 중단), `get_settings`, `set_theme`
  - 앱을 열면 엔진을 자동으로 시작한다. 끝내기(트레이 "종료" 또는 트레이 유지를 끈 상태에서 창 닫기)는 엔진을 정상 종료(컨테이너 정지)한 뒤 끝낸다(약 2~3초).
- 화면 `ui/src`: `store.tsx`(엔진 상태·목록·테마를 한곳에서 관리), `pages/`(컨테이너, 이미지, 상세, 설정), `components/`(사이드바, 헤더, 엔진 안내 패널, 배지).
- 타입은 `ui/src/types.ts`에 손으로 맞춘다(Rust `model.rs`, `app.rs`와 같은 모양).
- 시안의 토큰(색·반경)은 `ui/src/styles.css`의 CSS 변수. 테마는 Rust 설정 파일(`config.toml`의 `theme`)에 저장한다.

### 시안과 다른 점
- 엔진 카드의 Docker Engine 버전·메모리는 실제 값(`/version`, 배포판 `/proc/meminfo`의 사용량). 목록이 바뀔 때만 다시 읽는다(폴링 없음).
- 종료 코드 143(`docker stop`의 SIGTERM)은 빨간 "오류 종료"가 아니라 회색 "종료됨 (143)"으로 보인다. 137은 강제 종료·메모리 부족일 수 있어 오류로 둔다.
- 포트는 엔진이 알려 주는 호스트 IP를 그대로 보인다(`0.0.0.0:8080 → 80/tcp`). IPv6(`::`) 중복 줄은 숨긴다.
- 설정은 5단계에서 완성했다(아래). Docker 연동 섹션만 6단계에서 추가한다.

### 검증 (개발 PC, 릴리스 exe, 실제 엔진)
| 항목 | 결과 |
|---|---|
| 앱 시작 → 엔진 자동 시작 → 목록 | 시작 단계 문구 → 실행 중, 사이드바에 Docker 29.10.2, 메모리 표시 |
| 앱을 연 채 `docker run`으로 컨테이너 생성 | 목록이 자동 갱신(실행 중/종료됨/오류 종료 배지, 포트 `8080→80`) |
| 상세: 개요 | CPU·메모리·네트워크 실시간, 기본 정보, 포트, 마운트(bind 읽기 전용, volume) |
| 상세: 로그 | 실시간 수신, 오류(502, `[error]`)는 빨강, 4xx는 노랑, 맨 아래를 따라감 |
| 상세: 환경 변수 | SECRET·PASSWORD 값 가림 + "비밀 값 표시" |
| 중지/시작 버튼 | UI에서 누른 결과를 `docker inspect`로 확인(exited 143 → running) |
| 이미지 목록 | 사용 중 배지, 크기, 생성 시각 |
| 라이트 테마 | 전환 즉시 적용, 다시 열어도 유지(`config.toml`) |
| 엔진 중지 | 안내 패널 + 사이드바 `—`, 배포판 Stopped |
| 깨진 `daemon.json` | 오류 패널에 원인 마지막 줄 + "다시 시작" |
| 창 닫기 | 2.7초 만에 엔진 정상 종료, 남은 프로세스 0 |
| 유휴 CPU(창 열림, 엔진 실행, 컨테이너 목록 화면) | 30초에 약 125 ms (한 코어의 0.4%) |
| 메모리(비공개 합계: gorae + WebView2 6 + wsl 4 + conhost) | 약 221 MB (gorae.exe 작업 집합 32 MB) |
| 단위 테스트 | 62개 통과 |

### 아직 확인하지 못한 것
- 포커스 이동·스크린 리더 같은 접근성은 속성(`role`, `aria-*`)을 넣었지만 실제 보조기기로는 확인하지 않았다.
- 창을 다른 크기(900 px 최소 폭)로 줄였을 때의 줄바꿈은 눈으로 확인하지 않았다.
- 컨테이너가 수백 개일 때의 목록 성능(가상 스크롤 없음).

## 5단계: 트레이, 단일 인스턴스, 자동 시작, 첫 실행, 설정

### 동작
- **창 정책**: 창은 필요할 때 만들고(`show_main_window`, `tauri.conf.json`의 `create: false` + 설정대로 생성) 닫으면 **파괴**한다. 숨기기만 하면 WebView2 프로세스가 남아 메모리를 잡는다(측정은 아래).
- **트레이**(Tauri 내장 `tray-icon`): 왼쪽 클릭 = 창 열기. 오른쪽 클릭 메뉴 = `Gorae 열기` / `엔진 시작·중지`(상태에 따라 문구가 바뀌고, 시작·중지 중에는 비활성) / `종료`. 툴팁에 엔진 상태("Gorae — 엔진 실행 중").
- **창 닫기**: "창을 닫으면 트레이에서 계속 실행"이 켜져 있으면 앱과 엔진은 그대로 두고 창만 닫는다. 꺼져 있으면 엔진을 정상 종료하고 앱을 끝낸다. 트레이 `종료`는 항상 엔진을 정상 종료한 뒤 끝낸다.
- **단일 인스턴스**(`tauri-plugin-single-instance`): 다시 실행하면 새 프로세스는 바로 끝나고, 떠 있는 Gorae가 창을 연다(트레이에만 있었으면 새로 만든다).
- **로그인 시 시작**: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`의 `Gorae` 값 = `"<gorae.exe>" --background`. `--background`로 뜨면 창 없이 트레이로만 시작하고 엔진을 시작한다. 켜 둔 채 설치 폴더가 바뀌면 시작할 때 경로를 갱신한다. 관리자 권한 불필요.
- **첫 실행**(배포판이 없을 때): 엔진을 시작하지 않고 위치 선택 화면(시안 Installer 문구)을 연다. 고른 위치를 저장하고 `설치`를 누르면 엔진 시작 중 `wsl --import`가 그 위치에 배포판을 만든다("엔진 설치 중 (처음 한 번)"). 여유 5 GB 미만 드라이브는 고를 수 없다. `--background`로 떠도 첫 실행이면 창을 연다. WSL 자체가 없으면 첫 실행으로 보지 않고 기존 오류 패널이 안내한다.
- **설정**: 테마, 로그인 시 시작, 트레이 유지, 엔진 상태·주소, 배포판 위치(드라이브 목록 + 찾아보기 + 이동), 시스템 드라이브 여유 경고, **디스크 정리**(시안의 "삭제한 공간 자동 회수" 스위치 대신: 스파스 VHD는 공간을 돌려주지 않음, docs/rootfs.md), 엔진 재시작, 정보(로그 폴더 열기), 위험 영역 "배포판 초기화"(2단계 확인).
- 위치 이동: 폴더 검증(비어 있음·공간) → 엔진 중지 → `wsl -t` → **VHD가 풀릴 때까지 대기** → `wsl --manage --move` → 설정 저장 → 엔진 재시작.

### 실측으로 알게 된 것
- `wsl -t gorae` 직후에도 WSL VM이 VHD를 쥐고 있어 `--manage --move`가 `ERROR_SHARING_VIOLATION`으로 실패한다(VM 유휴 종료까지 약 20~60초). `wsl.exe`를 반복 호출하면 VM 유휴 타이머가 늘어나므로 재시도로는 해결되지 않았고(36초 재시도 실패), VHD 파일을 독점으로 열어 보며 기다리는 방식(`wsl::wait_vhd_released`, 최대 120초)으로 해결했다. `wsl --shutdown`은 사용자의 다른 배포판까지 끄므로 쓰지 않는다. 다른 WSL 배포판이 실행 중이라 VM이 안 꺼지면 시간 초과 오류로 안내한다.
- 그래서 위치 이동은 데이터 크기와 상관없이 최소 1분 안팎 걸릴 수 있다(개발 PC: 이동 + 되돌리기 왕복 테스트가 158초).

### 검증 (개발 PC, 릴리스 exe, 실제 엔진)
| 항목 | 결과 |
|---|---|
| 창을 닫음(트레이 유지) | 프로세스 7개·비공개 212 MB → **1개·11 MB**, 엔진은 계속 실행 |
| `--background` 시작 | 창·WebView 없음, 엔진 실행, 1개 프로세스·7 MB, 유휴 CPU 30초에 0 ms |
| 두 번째 실행 | gorae 프로세스는 계속 1개, 창이 다시 열림 |
| 트레이 툴팁·메뉴 | "Gorae — 엔진 실행 중", 열기/엔진 중지/종료. 중지를 누르면 배포판 Stopped·포트 닫힘, 메뉴 문구가 "엔진 시작"으로 바뀜, 다시 누르면 Running |
| 트레이 "종료" | 2.4초에 엔진 정상 종료, 남은 프로세스 0 |
| 트레이 유지 끔 + 창 닫기 | 1.9초에 엔진 정상 종료 후 앱 종료 |
| 첫 실행 | 배포판을 지운 뒤 실행 → 위치 선택 화면, D: 선택 → 설치 → 시작 중 문구 → 실행 중, `config.toml`에 `data_dir = 'D:\gorae\wsl'`, `D:\gorae\wsl\ext4.vhdx` 생성 |
| 위치 이동(엔진 API) | 다른 폴더로 이동 → 시작·ping → 원래 위치로 되돌리기 → 시작·ping, 실행 중 이동은 거부(e2e `move_data_there_and_back`) |
| 디스크 정리·배포판 초기화 | e2e `clean_disk_restarts_engine`, `reset_recreates_distro` 통과 |
| 자동 시작 레지스트리 | 임시 이름으로 쓰기·읽기·삭제 단위 테스트(앱이 쓰는 `Gorae` 값은 개발 PC에 등록하지 않음) |
| 단위 테스트 | 67개 통과 |

스크린샷: `docs/screenshots/step5-first-run.png`, `step5-settings.png`, `step5-tray-menu.png`.

### 아직 확인하지 못한 것
- "로그인 시 시작"을 실제로 켜고 Windows에 다시 로그인해 보는 것(레지스트리 쓰기만 테스트).
- 설정 화면의 위치 이동·디스크 정리·초기화 버튼을 UI에서 눌러 보는 것(위치 변경 패널이 뜨는 것까지만 확인, 동작 자체는 엔진 API e2e로 검증).
- 16 px 트레이 전용 단순화 아이콘은 만들지 않았다(앱 아이콘을 그대로 사용).
- 기본값은 "로그인 시 시작" 꺼짐(시안은 켜짐). 설치기(7단계)에서 선택으로 묻는다.

## 1.0.0 기능 추가분
- 컨테이너: Compose 프로젝트별 그룹(실행 수 표시, 그룹 단위 시작·중지·재시작·삭제), 단독 컨테이너 그룹, 행별 삭제(실행 중이면 확인 대화상자), 게시 포트 표시를 누르면 `http://localhost:<포트>` 열기(`open_url`은 localhost/127.0.0.1만 허용).
- 상세: `docker run` 명령 복사(비밀로 판별된 환경 변수는 `<비밀값>`), 삭제.
- 이미지: 받기(pull, 진행률), 행별 삭제, 태그 없는 이미지 정리. 오류는 한국어로 안내(사내 CA 필요 시 설정 › 네트워크 안내 포함).
- 볼륨: 목록(이름순, 익명 볼륨은 뒤쪽·`익명` 표시), 쓰는 컨테이너(중지된 것 포함), 삭제(확인 대화상자, 사용 중이면 거부 안내), 미사용 익명 볼륨 정리. 크기는 `/system/df`가 느려서 보여 주지 않는다.
- 설정 › 정보: 진단 정보 복사(사용자명, 프록시 `user:pw@` 마스킹).
- 개발 PC 릴리스 exe로 컨테이너·이미지·설정 화면과 라이트 모드를 캡처해 확인. 상세 화면, 확인 대화상자, 진단 복사 버튼은 화면으로 직접 확인하지 않았다(코드와 e2e로만 검증).
