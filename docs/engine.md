# engine 모듈 설계

`src-tauri/src/engine/`은 WSL 점검, 배포판 import, dockerd 시작/중지, Windows 쪽 중계, 헬스체크를 맡는다.
UI와 트레이는 `Engine::subscribe()`로 상태를 받아서 그리기만 한다.

## 구성

| 파일 | 역할 |
|---|---|
| `mod.rs` | `Engine`(상태 머신), 시작·중지·데이터 이동·디스크 정리 직렬화, 이동 대상 검증, 여유 공간 조회 |
| `wsl.rs` | wsl.exe 호출(항상 `CREATE_NO_WINDOW`, `WSL_UTF8=1`), 인자 생성, import/terminate/move/compact, 등록 정보(레지스트리)에서 배포판 위치 조회 |
| `decode.rs` | wsl.exe 출력 디코딩(UTF-16LE/UTF-8 자동 판별), `wsl -l -q` 파싱 |
| `error.rs` | 오류 종류, 한국어 제목·해결 안내, 언어 무관 오류 코드로 원인 분류 |
| `daemon.rs` | dockerd 실행·보유, 로그 수집(`dockerd.log` + 마지막 15줄), 종료 감시 |
| `relay.rs` | Windows `127.0.0.1:<port>` 리스너, 연결마다 `wsl.exe --exec gorae-relay` 중계, 연결 풀 |
| `ping.rs` | 중계를 거친 `GET /_ping` |
| `pathfix.rs` | 클라이언트→엔진 요청 중 `containers/create`의 Windows 경로를 `/mnt/...`로 변환 |

## 상태

```
Stopped ─start()─▶ Starting(CheckingWsl → [Importing] → StartingDaemon → WaitingForEngine) ─▶ Running
Running ─stop()─▶ Stopping ─▶ Stopped
Running ─dockerd 비정상 종료─▶ Error(DockerdExited)
어느 단계든 실패 ─▶ Error(원인)
Stopped/Error ─move_data()/clean_disk()─▶ Maintenance ─▶ Stopped (clean_disk는 실행 중이었으면 다시 Running)
```

## 시작 순서

1. `wsl --status` — 실패하면 출력의 오류 코드로 WSL 미설치/업데이트 필요/가상화 꺼짐을 구분한다.
2. `wsl -l -q`에 `gorae`가 없으면 `wsl --import gorae <data_dir> <rootfs> --version 2`.
   `data_dir`은 설정값(기본 `%LOCALAPPDATA%\gorae\wsl`), rootfs는 `gorae.exe` 옆의 `gorae-rootfs.tar`(개발 중에는 `GORAE_ROOTFS`).
3. 중계 리슨 시작 — 포트 충돌(`AddrInUse`)과 Windows 예약 포트(`PermissionDenied`)를 dockerd를 띄우기 전에 알린다.
4. 남아 있는 dockerd 정리(이전 Gorae가 비정상 종료한 경우). 붙들던 wsl.exe가 없어지면 WSL이 약 10초 안에 dockerd를 끝내지만 기다리지 않는다.
5. `wsl.exe -d gorae -u root --exec /usr/bin/dockerd -H unix:///var/run/docker.sock` 실행·보유.
6. 250 ms 간격으로 `/_ping`(시도당 30초 제한), 최대 180초(보안 프로그램이 많은 PC 대비). 시간 초과 시 오류에 dockerd.log 끝부분(최대 1500바이트)을 붙인다. 그사이 dockerd가 끝나면 즉시 `DockerdExited`(로그 마지막 줄 포함).
7. 연결 풀을 켜고 `Running`. 이후 dockerd 종료를 감시한다(폴링 없이 프로세스 종료 대기).

## 중지 순서

배포판 안 dockerd에 SIGTERM(최대 20초 대기, 컨테이너 정지) → `wsl -t gorae` → 보유 wsl.exe 정리 → 중계 닫기.

## 연결 풀

- 연결마다 wsl.exe를 새로 띄우면 첫 바이트까지 약 90~100 ms가 더 걸린다. 미리 띄워 둔 gorae-relay 연결(기본 2개)을 꺼내 쓴다.
- 연결을 꺼낼 때만 다시 채운다. 유휴 상태에서는 프로세스를 새로 띄우지 않으므로 CPU를 쓰지 않는다.
- 풀 연결은 `max_idle`(기본 60초)이 지나면 버린다. dockerd가 요청 없는 연결을 닫기 전에 버리기 위함이다.

## 데이터 위치와 디스크 정리

> 위치 이동은 `wsl -t` 뒤 VM이 VHD를 놓을 때까지 기다린다(`wsl::wait_vhd_released`, 실측은 docs/ui.md 5단계). `Engine::reset()`은 `wsl --unregister` 후 새로 import한다.

- 실제 위치는 WSL 등록 정보(`HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss\{GUID}\BasePath`, `\\?\` 접두사 제거)를 기준으로 한다.
- `move_data(new_dir)`: 엔진이 꺼져 있어야 한다. 대상은 절대 경로, 현재 폴더와 다르고 그 안쪽이 아니며, 비어 있거나 없는 폴더,
  여유 공간이 VHD 크기의 110% 이상이어야 한다. `wsl -t` → `wsl --manage gorae --move`. 설정 저장은 호출자가 한다.
- `clean_disk()`: 실행 중이면 `fstrim /` → 중지 → `wsl --manage gorae --compact` → 다시 시작. 스파스 VHD는 쓰지 않는다(docs/rootfs.md).

## 로그

- 앱: `%LOCALAPPDATA%\gorae\logs\gorae.log.YYYY-MM-DD` (일 단위, 7개 보관, `GORAE_LOG`로 수준 조절)
- dockerd: `%LOCALAPPDATA%\gorae\logs\dockerd.log` (10 MB 넘으면 시작 시 `.1`로 넘김)

## 검증 결과 (개발 PC: Windows 10 22H2, WSL 3.0.5)

| 항목 | 결과 |
|---|---|
| 단위 테스트 | 40개 통과 (`cargo test --all-targets`) |
| 종단 간 테스트 (`-- --ignored --test-threads=1`) | 4개 통과: 시작·`/version`·half-close·동시 20연결·중지 후 포트 반환, 포트 충돌, 등록 경로, 재시작 |
| 새 배포판 import | 다시 빌드한 rootfs를 `D:\gorae\wsl`에 import한 뒤 같은 4개 통과 |
| `docker run -i`(stdin 열린 채) | 컨테이너가 끝나면 종료. socat 때는 15초 넘게 멈춤(docs/rootfs.md) |
| `hello-world` (Windows CLI, 중계 경유) | 정상 출력 |
| dockerd가 시작 직후 종료(깨진 `daemon.json`) | 1.8초 만에 `DockerdExited`, 오류 메시지 마지막 줄 표시 |
| 디스크 정리 (`clean`) | 300 MB → 274 MB, 17초(이미지가 거의 없는 상태) |
| 엔진 유휴 CPU | 20초 동안 0 ms, 작업 집합 13 MB(디버그 예제 프로그램) |
| 풀 연결 유휴 한계 | 200초까지 정상, 320초에는 끊김 → `max_idle` 60초는 안전 |

### 지연 시간
- `docker ps`: 평균 약 220~280 ms. 풀을 켜도 사실상 같다(풀 적용 전 203 ms). `docker ps`는 연결 하나이고 풀에서 꺼내도 `wsl.exe`가 이미 떠 있는 만큼만 줄어드는데, 그 차이가 측정 오차 안이다. 풀 효과는 연결이 여러 개인 `docker run`에서 봐야 하는데 아래 이유로 따로 측정하지 못했다.
- `docker run --rm alpine true`: 중계 경유 약 2.6초, **배포판 안에서 직접 실행해도 약 2.3~2.8초**. 중계가 아니라 엔진 자체가 느리다.
  원인은 데이터 위치로 보인다. 개발 PC의 `D:`는 HDD(WD10EZEX), `C:`는 SSD이고, 배포판을 `D:\gorae\wsl`로 옮긴 뒤 컨테이너 생성·삭제(fsync가 많은 작업)가 느려졌다.
  (이동 전 측정은 0.8초.) C:로 되돌려 확인한 것은 아니므로 가설이다. 8단계 README에 "엔진 데이터는 SSD에 두는 것이 좋다"를 적는다.

### 알려진 한계
- 엔진을 켠 채 Gorae가 비정상 종료하면 dockerd는 약 10초 안에 WSL이 정리한다. 다음 시작 때도 남은 dockerd를 먼저 정리한다.
- `move_data`는 코드만 있고 이번 단계에서 실제 이동은 다시 시험하지 않았다(1단계에서 `wsl --manage --move` 수동 시험 완료, 대상 검증은 단위 테스트).