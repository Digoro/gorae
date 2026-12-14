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
  - 앱을 열면 엔진을 자동으로 시작하고, 창을 닫으면 엔진을 정상 종료(컨테이너 정지)한 뒤 끝낸다(약 3초).
- 화면 `ui/src`: `store.tsx`(엔진 상태·목록·테마를 한곳에서 관리), `pages/`(컨테이너, 이미지, 상세, 설정), `components/`(사이드바, 헤더, 엔진 안내 패널, 배지).
- 타입은 `ui/src/types.ts`에 손으로 맞춘다(Rust `model.rs`, `app.rs`와 같은 모양).
- 시안의 토큰(색·반경)은 `ui/src/styles.css`의 CSS 변수. 테마는 Rust 설정 파일(`config.toml`의 `theme`)에 저장한다.

### 시안과 다른 점
- 엔진 카드의 Docker Engine 버전·메모리는 실제 값(`/version`, 배포판 `/proc/meminfo`의 사용량). 목록이 바뀔 때만 다시 읽는다(폴링 없음).
- 종료 코드 143(`docker stop`의 SIGTERM)은 빨간 "오류 종료"가 아니라 회색 "종료됨 (143)"으로 보인다. 137은 강제 종료·메모리 부족일 수 있어 오류로 둔다.
- 포트는 엔진이 알려 주는 호스트 IP를 그대로 보인다(`0.0.0.0:8080 → 80/tcp`). IPv6(`::`) 중복 줄은 숨긴다.
- 설정에는 지금 동작하는 항목만 있다(테마, 엔진 상태·주소·재시작, 정보). 로그인 시 시작·트레이·배포판 위치·디스크 정리·Docker 연동은 5·6단계에서 추가한다.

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