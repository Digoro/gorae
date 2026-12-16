<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/gorae/logo-dark.svg">
    <img src="docs/gorae/logo.svg" alt="Gorae" height="72">
  </picture>
</h1>

**Docker Desktop 없이, Windows에서 Docker를.**
설치 한 번으로 전용 WSL2에 Docker 엔진을 준비하고, 가벼운 관리 화면으로 컨테이너·이미지·볼륨을 다룹니다.

![Gorae 컨테이너 화면](docs/screenshots/containers.png)

## 왜 Gorae인가

- **가볍습니다.** 앱은 5 MB, 창을 닫아 두면 메모리 약 11 MB, 엔진은 5초 안에 켜집니다.¹
- **설치가 끝입니다.** 엔진 배포판과 `docker` CLI가 설치 파일에 들어 있습니다. 관리자 권한도, 인터넷도 필요 없습니다.
- **기존 명령 그대로.** `docker`, `docker compose`를 터미널에서 평소처럼 씁니다.
- **Windows 경로가 그냥 됩니다.** `-v C:\Users\me\app:/app`, compose의 `./data`가 자동으로 WSL 경로로 바뀝니다. 한글·공백 경로도 됩니다.
- **회사 네트워크에 맞춥니다.** 프록시와 CA 인증서를 설정 화면에서 지정하면 엔진에 적용됩니다.
- **막히면 한 번에 공유.** 개인정보를 가린 진단 정보를 클릭 한 번으로 복사합니다.

<sub>¹ 개발 PC에서 측정한 값입니다(엔진 시작은 이미지가 거의 없는 상태 기준).</sub>

## 화면

Compose 프로젝트별 묶음, 포트 클릭으로 `localhost` 열기, `docker run` 명령 복사, 실시간 로그와 CPU·메모리.

| 이미지 | 볼륨 |
|---|---|
| ![이미지](docs/screenshots/images.png) | ![볼륨](docs/screenshots/volumes.png) |

라이트 모드도 있습니다.

![라이트 모드](docs/screenshots/containers-light.png)

## 설치

`Gorae-Setup-<버전>.exe`를 실행합니다. `%LOCALAPPDATA%\Programs\Gorae`에 설치되며 관리자 권한은 필요 없습니다.

- 요구 사항: Windows 10 22H2 / Windows 11 (x64), **WSL2와 CPU 가상화가 켜져 있어야 합니다**
  (관리자 PowerShell에서 `wsl --install --no-distribution` 후 재부팅. Gorae는 켜 주지 않고 안내만 합니다).
  WebView2는 설치 파일에 포함되어 있습니다.
- 설치 중 선택: Docker 연동(`DOCKER_HOST`, PATH, docker context), 로그인 시 자동 시작, 엔진 데이터 위치.
- 설치 후 **새 터미널**을 열면 `docker` 명령이 Gorae 엔진을 씁니다. 사일런트 설치는 [docs/installer.md](docs/installer.md).

## 할 수 있는 것

- 컨테이너 시작·중지·재시작·삭제, 로그, 환경 변수, 실시간 CPU·메모리
- Compose 프로젝트별 그룹과 일괄 동작, 게시 포트를 눌러 `http://localhost:<포트>` 열기
- 상세 화면에서 같은 컨테이너를 다시 만드는 `docker run` 명령 복사(비밀 환경 변수는 가려짐)
- 이미지 받기(진행률), 삭제, 태그 없는 이미지 정리
- 볼륨 목록(쓰는 컨테이너 표시), 삭제, 미사용 익명 볼륨 정리
- 엔진 데이터 위치 변경, 디스크 정리(지운 이미지의 공간을 Windows에 돌려줌), 다크·라이트 테마
- 창을 닫아도 트레이에서 엔진 유지, 트레이 메뉴의 "종료"로 엔진을 정상 종료

## 알아 둘 점

- 게시한 포트(`-p 8080:80`)는 Windows의 `localhost`에서만 접속됩니다. 엔진 포트(2375)도 `127.0.0.1`에만 열립니다.
- Windows 폴더를 바인드하면(`/mnt/c`) WSL 파일 시스템보다 느리고, **DB 데이터 폴더는 권한 오류가 날 수 있습니다.**
  DB는 named volume(`-v pgdata:/var/lib/postgresql/data`)을 쓰세요.
- 엔진 데이터는 하나의 `ext4.vhdx`에 쌓입니다. 기본 위치는 `C:` 아래이니 이미지를 많이 쓴다면 설치 때 여유 있는 드라이브를 고르세요
  (최소 5 GB). 나중에 설정에서 옮길 수 있습니다. SSD를 권장합니다.
- 지원하지 않는 것: Kubernetes, 확장 기능, 자동 업데이트, 컨테이너 생성 화면, 이미지 빌드·레지스트리 로그인·네트워크 관리 화면(CLI 사용).
- `host.docker.internal`은 기본 제공되지 않습니다.
- Docker Desktop과 동시에 켜 두는 것은 권장하지 않습니다(`docker` 명령이 어느 엔진을 쓰는지 헷갈립니다).
- Gorae를 종료하면 엔진과 함께 컨테이너도 멈춥니다. 기존 WSL 배포판은 건드리지 않습니다.

## 오프라인 환경

설치 파일에 엔진 배포판과 `docker` CLI가 들어 있어 인터넷 없이 설치·실행됩니다. WSL2 기능과 가상화는 미리 켜져 있어야 합니다.
이미지는 인터넷이 되는 PC에서 옮겨 옵니다.

```
docker save -o nginx.tar nginx:latest        # 인터넷이 되는 PC
docker load -i nginx.tar                      # 오프라인 PC
```

## 제거

"앱 및 기능"에서 Gorae를 제거하면 엔진을 멈추고 환경 변수·PATH·자동 시작 항목을 되돌립니다.
엔진 데이터(이미지·컨테이너·볼륨)를 함께 지울지 묻고, 기본값은 "지우지 않음"입니다.

## 개발

- 구성: `src-tauri/`(Rust, Tauri 2), `ui/`(React·TypeScript·Tailwind), `tools/gorae-relay/`(배포판 안 중계기), `scripts/`.
- 배포판 이미지: `scripts/build-rootfs.ps1` → `dist\gorae-rootfs.tar` ([docs/rootfs.md](docs/rootfs.md)).
- 설치 파일: `scripts\build-installer.ps1` ([docs/installer.md](docs/installer.md)). `-SkipBuild`를 쓰려면 먼저
  `node ui\node_modules\@tauri-apps\cli\tauri.js build --no-bundle`로 만든 exe여야 합니다(그냥 `cargo build --release`의 exe는 화면 파일이 없어 창이 비어 있습니다).
- 문서: [docs/engine.md](docs/engine.md), [docs/docker.md](docs/docker.md), [docs/ui.md](docs/ui.md),
  [docs/docker-integration.md](docs/docker-integration.md), [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md).

---

Made by 이상훈 (digoro)
