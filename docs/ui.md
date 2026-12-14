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