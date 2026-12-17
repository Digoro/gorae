<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/gorae/logo-dark.svg">
    <img src="docs/gorae/logo.svg" alt="Gorae" height="72">
  </picture>
</h1>

<p align="center"><b>Docker 엔진 매니저</b> · Docker Desktop 없이, Windows에서 Docker를.</p>

Gorae는 설치 한 번으로 전용 WSL2에 Docker 엔진을 준비하고, 가벼운 관리 화면으로 컨테이너·이미지·볼륨을 다루게 해 주는 Windows 앱입니다.
터미널의 `docker`, `docker compose`는 그대로 쓰고, 켜고 끄고 둘러보는 일은 화면에서 합니다.

![컨테이너 화면](assets/screenshots/containers.png)

## 다운로드

[**최신 릴리스에서 Gorae-Setup 받기**](https://github.com/Digoro/gorae/releases/latest) — 받은 파일을 실행하면 설치되고 트레이에 상주합니다(관리자 권한 불필요). 직접 빌드하려면 아래 [개발](#개발)을 참고하세요.

## 왜 Gorae인가

- **가볍습니다.** 앱은 5 MB, 창을 닫아 두면 메모리 약 11 MB, 엔진은 5초 안에 켜집니다.¹
- **설치가 끝입니다.** 엔진 배포판과 `docker` CLI가 설치 파일에 들어 있습니다. 관리자 권한도, 인터넷도 필요 없습니다.
- **기존 명령 그대로.** 터미널에서 `docker`, `docker compose`를 평소처럼 씁니다.
- **Windows 경로가 그냥 됩니다.** `-v C:\Users\me\app:/app`, compose의 `./data`가 자동으로 WSL 경로로 바뀝니다. 한글·공백 경로도 됩니다.
- **회사 네트워크에 맞춥니다.** 프록시와 CA 인증서를 설정 화면에서 지정하면 엔진에 적용됩니다.
- **막히면 한 번에 공유.** 개인정보를 가린 진단 정보를 클릭 한 번으로 복사합니다.

<sub>¹ 개발 PC에서 측정한 값입니다(엔진 시작은 이미지가 거의 없는 상태 기준).</sub>

## 화면

### 컨테이너
Compose 프로젝트별로 묶어 보여 주고, 그룹 단위로 시작·중지·재시작·삭제합니다. 게시한 포트(`-p 8080:80`)는 Gorae가 Windows `localhost`로 이어 주고(UDP와 `127.0.0.1`로 게시한 포트는 제외), 포트를 누르면 브라우저로 열리고,
상세 화면에서는 실시간 로그와 CPU·메모리, 환경 변수, 같은 컨테이너를 다시 만드는 `docker run` 명령 복사(비밀 값은 가려짐)를 제공합니다.

### 이미지와 볼륨
이미지는 이름만 입력해 받고(진행률 표시), 안 쓰는 것을 골라 지웁니다. 볼륨은 어떤 컨테이너가 쓰는지 한눈에 보이고,
지우기 전에 데이터가 사라진다는 확인을 거칩니다.

| 이미지 | 볼륨 |
|---|---|
| ![이미지](assets/screenshots/images.png) | ![볼륨](assets/screenshots/volumes.png) |

### 설정
엔진 데이터 위치 변경, 디스크 정리, 터미널 연동(`DOCKER_HOST`, PATH, docker context), 프록시와 CA 인증서, 진단 정보 복사가 한 화면에 있습니다.

![설정](assets/screenshots/settings.png)

### 라이트 모드

![라이트 모드](assets/screenshots/containers-light.png)

## 설치

`Gorae-Setup-<버전>.exe`를 실행합니다. `%LOCALAPPDATA%\Programs\Gorae`에 설치되며 관리자 권한은 필요 없습니다.

- 요구 사항: Windows 10 22H2 / Windows 11 (x64), **WSL2와 CPU 가상화가 켜져 있어야 합니다**
  (관리자 PowerShell에서 `wsl --install --no-distribution` 후 재부팅. Gorae는 켜 주지 않고 안내만 합니다).
  WebView2는 설치 파일에 포함되어 있습니다.
- 설치 중 선택: Docker 연동(`DOCKER_HOST`, PATH, docker context), 로그인 시 자동 시작, 엔진 데이터 위치.
- 설치 후 **새 터미널**을 열면 `docker` 명령이 Gorae 엔진을 씁니다.

## 동작 방식

```
터미널의 docker ──▶ 127.0.0.1:2375 (Gorae) ──▶ WSL2 배포판 "gorae" 안의 Docker 엔진
```

- 엔진은 Gorae 전용 WSL2 배포판(Alpine) 안에서만 돕니다. 사용 중인 다른 WSL 배포판은 건드리지 않습니다.
- Windows에서 엔진 포트(`127.0.0.1:2375`)로 들어온 요청을 Gorae가 배포판으로 전달합니다. 이 길목에서 Windows 경로를 WSL 경로로 바꿔 줍니다.
- 이미지·컨테이너·볼륨은 배포판의 가상 디스크 `ext4.vhdx` 한 파일에 저장됩니다. 위치는 설치 때 고르고, 나중에 설정에서 옮길 수 있습니다.
- 창을 닫아도 트레이에서 엔진이 유지되고, 트레이의 "종료"를 누르면 컨테이너를 정상 종료한 뒤 끝납니다.

## Q&A

### Q. Docker Desktop을 대신할 수 있나요?
**A.** 컨테이너를 만들고 돌리는 일(`docker`, `docker compose`)과 관리 화면은 대신합니다. Kubernetes, 확장 기능, 자동 업데이트는 없습니다.
Docker Desktop과 동시에 켜 두면 `docker` 명령이 어느 엔진을 쓰는지 헷갈리니 하나만 쓰세요.

### Q. 데이터는 어디에 쌓이나요? 디스크가 부족해요.
**A.** `ext4.vhdx` 파일에 쌓이고 기본 위치는 `C:` 아래입니다. 이미지를 많이 쓴다면 설치 때 여유 있는 드라이브를 고르세요(최소 5 GB, SSD 권장).
이미지를 지워도 파일은 자동으로 줄지 않습니다. 설정의 **디스크 정리**를 누르면 Windows에 공간이 돌아옵니다(엔진이 잠시 멈춥니다).

### Q. DB 컨테이너가 권한 오류로 죽어요.
**A.** Windows 폴더(`/mnt/c`)를 DB 데이터 폴더로 바인드하면 WSL 파일 시스템 특성상 권한 오류가 날 수 있습니다.
DB는 named volume을 쓰세요: `-v pgdata:/var/lib/postgresql/data`

### Q. 포트가 다른 PC에서 안 열려요.
**A.** 게시한 포트(`-p 8080:80`)와 엔진 포트(2375)는 Windows의 `localhost`에서만 열립니다. 의도된 동작입니다.

### Q. `-p 127.0.0.1:5432:5432`로 게시한 포트가 Windows에서 안 열려요.
**A.** Gorae는 `-p 5432:5432`처럼 모든 주소로 게시한 TCP 포트만 Windows `localhost`로 이어 줍니다. `127.0.0.1`로 한정해 게시한 포트와 UDP 포트는 지원하지 않습니다. `-p 5432:5432`로 게시하세요.

### Q. `host.docker.internal`이 안 돼요.
**A.** 기본 제공되지 않습니다.

## 오프라인 환경

설치 파일에 엔진 배포판과 `docker` CLI가 들어 있어 인터넷 없이 설치·실행됩니다. WSL2 기능과 가상화는 미리 켜져 있어야 합니다.
이미지는 인터넷이 되는 PC에서 옮겨 옵니다.

```
docker save -o nginx.tar nginx:latest        # 인터넷이 되는 PC
docker load -i nginx.tar                      # 오프라인 PC
```

## 개발

- 구성: `src-tauri/`(Rust, Tauri 2), `ui/`(React·TypeScript·Tailwind), `tools/gorae-relay/`(배포판 안 중계기), `scripts/`, `installer/`(Inno Setup).
- 배포판 이미지: `scripts/build-rootfs.ps1` → `dist\gorae-rootfs.tar`.
- 설치 파일: `scripts\build-installer.ps1`. `-SkipBuild`를 쓰려면 먼저
  `node ui\node_modules\@tauri-apps\cli\tauri.js build --no-bundle`로 만든 exe여야 합니다(그냥 `cargo build --release`의 exe는 화면 파일이 없어 창이 비어 있습니다).
- 브랜드(로고, 색, 글꼴) 규칙: [docs/BRAND.md](docs/BRAND.md). 서드파티 구성요소와 라이선스: [THIRD_PARTY.md](THIRD_PARTY.md).
