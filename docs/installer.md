# 설치 파일 (7단계)

배포물은 `Gorae-Setup-<버전>.exe` 하나다(Inno Setup 7.1.1). 사용자 단위 설치라 관리자 권한이 필요 없다.

## 구성
- `gorae.exe`, `gorae-rootfs.tar`(Alpine+dockerd), `bin\docker.exe`, `bin\cli-plugins\*`, `THIRD_PARTY.md`
- (선택) WebView2 독립 설치기: 설치 중 WebView2가 없을 때만 실행. 없는 채로 빌드하면(`-NoWebView2`) 약 83 MB, 포함하면 약 380 MB로 예상(포함 빌드는 아직 측정 전).
- 기본 경로 `%LOCALAPPDATA%\Programs\Gorae`.

## 설치 중 선택
- 작업: Docker 연동(기본 켬), Windows 시작 시 실행(기본 끔), 바탕화면 아이콘(기본 끔)
- 엔진 데이터 위치 페이지: 고정 드라이브 목록과 여유 공간, 5 GB 미만이면 진행 불가, 시스템 드라이브면 경고.
  이미 `config.toml`에 `data_dir`가 있으면(업그레이드) 이 페이지를 건너뛴다.
- 사일런트 설치: `/VERYSILENT /TASKS="integrate,autostart" /DATADIR="D:\gorae\wsl"`. 메시지 상자는 `/SUPPRESSMSGBOXES`로 숨겨진다.

## gorae.exe 명령줄 (설치기가 호출, `src-tauri/src/cli.rs`)
| 명령 | 동작 |
|---|---|
| `--setup [--data-dir <경로>] [--autostart] [--integrate]` | 창 없이 설정 적용. 데이터 위치는 배포판이 아직 없을 때만 반영 |
| `--uninstall-cleanup [--remove-data]` | Docker 연동·자동 시작 되돌리기. `--remove-data`면 배포판과 데이터도 삭제 |
| `--quit` | 실행 중인 Gorae에 종료를 요청(엔진을 정상 종료한 뒤 끝남) |

설치·제거·업그레이드 때는 실행 중인 Gorae를 `--quit`으로 끝내고(최대 60초, 뮤텍스 `Gorae-AppMutex`로 확인) 진행한다.
제거 시 엔진 데이터를 지울지 묻는다(기본 아니오, 사일런트 제거는 데이터를 남김).

## 만드는 법
```
powershell -File scripts\install-innosetup.ps1     # 한 번만
powershell -File scripts\build-installer.ps1        # 빌드 + CLI + 설치기. -SkipBuild, -NoWebView2 옵션
```
결과: `dist\installer\Gorae-Setup-<버전>.exe`와 `.sha256`. 먼저 `dist\gorae-rootfs.tar`가 있어야 한다.

## 검증 결과 (개발 PC: Windows 10 Home 22H2, 2026-12-15)
| 항목 | 결과 |
|---|---|
| 사일런트 설치/파일 배치/제거 항목 등록 | 확인 |
| 실행 중 업그레이드: `--quit` → 엔진 정상 종료(약 2초) → 덮어쓰기 | 확인 |
| 연동·자동 시작 선택 설치 후 레지스트리(Run, DOCKER_HOST, PATH), 사일런트 제거 후 원복(PATH·config.json 동일) | 확인 |
| 새 PC 흐름: 배포판·설정 없음 → 설치(`/DATADIR`) → 첫 실행이 마법사 없이 `D:\gorae\wsl`로 import, 엔진 Running, `docker version` 29.10.2 | 확인 |
| 설치 후 WSL 점검 | 버그 수정: 32비트 설치기에서 `{sys}\wsl.exe`가 리디렉션돼 있다고 오판(`sys=0`, `Sysnative=1`을 로그로 확인). 세 경로를 모두 확인하도록 수정, 안내 창은 `SuppressibleMsgBox`로 바꿔 사일런트에서 뜨지 않게 함 |
| 대화형 마법사 화면(데이터 위치 페이지) 시각 확인 | **미확인** |
| WebView2 포함 빌드 | **미확인**(WebView2 설치기 다운로드·서명은 확인) |
| WebView2 없는 PC, WSL 없는 PC에서의 동작 | **미확인**(개발 PC에는 둘 다 있음) |
