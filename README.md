# Gorae (고래)

Docker Desktop 대신 쓰는 Windows용 데스크톱 앱입니다. Docker Engine은 전용 WSL2 배포판(`gorae`, Alpine) 안에서 돌고,
Gorae는 그 엔진을 켜고 끄고 컨테이너 상태를 보여 줍니다. 기존 WSL 배포판은 건드리지 않습니다.

## 요구 사항
- Windows 10 22H2 / Windows 11 (x64)
- **WSL2와 CPU 가상화가 이미 켜져 있어야 합니다.** Gorae는 이를 켜 주지 않고 안내만 합니다
  (관리자 PowerShell에서 `wsl --install --no-distribution` 후 재부팅).
- WebView2 런타임(Windows 11은 기본 포함). 설치 파일에 WebView2 설치기를 넣어 빌드한 경우 없으면 자동 설치됩니다.

## 설치
`Gorae-Setup-<버전>.exe` 하나를 실행합니다. 관리자 권한은 필요 없고 `%LOCALAPPDATA%\Programs\Gorae`에 설치됩니다.
- 설치 중 선택: Docker 연동(`DOCKER_HOST`, PATH, docker context), Windows 시작 시 실행(기본 꺼짐), 엔진 데이터 위치.
- 설치 후 **새 터미널**을 열어야 `docker` 명령과 `DOCKER_HOST`가 적용됩니다.
- 사일런트 설치와 명령줄 옵션은 [docs/installer.md](docs/installer.md).

### 디스크 공간과 위치
- 엔진 데이터(이미지·컨테이너·볼륨)는 하나의 `ext4.vhdx` 파일에 쌓이며 기본 위치는 `C:` 아래(`%LOCALAPPDATA%\gorae\wsl`)입니다.
  **이미지를 많이 쓰면 수십 GB가 될 수 있으니 C: 여유 공간을 확인하세요.** 설치 때 여유가 큰 드라이브를 고를 수 있고
  (최소 5 GB 필요), 나중에 설정에서 옮길 수 있습니다.
- **SSD에 두는 것을 권장합니다.** 개발 PC에서 HDD에 두었더니 `docker run` 시작이 SSD보다 느렸습니다(HDD 약 2.5초, SSD 약 0.8초로 추정; 같은 조건의 정밀 비교는 하지 않았음).
- VHD는 파일을 지워도 줄지 않습니다. 설정의 "디스크 정리"(fstrim → 엔진 중지 → compact)로 줄입니다.

## 사용
- 창을 닫아도 엔진은 트레이에서 계속 실행됩니다. 트레이 메뉴의 "종료"를 누르면 엔진을 정상 종료한 뒤 끝납니다.
- 창이 없을 때 Gorae는 프로세스 1개, 약 11 MB입니다(창을 열면 WebView2 때문에 늘어납니다).
- 컨테이너 시작/중지/재시작, 로그, 환경 변수, CPU·메모리 실시간 보기를 제공합니다.
- 프록시·사내 CA 인증서는 설정 화면에서 지정하면 엔진 쪽에 반영됩니다.
- 컨테이너·이미지 삭제, 이미지 받기(pull, 진행률 표시), 태그 없는 이미지 정리를 화면에서 할 수 있습니다.
- Compose 프로젝트별로 묶어 보여 주고 그룹 단위로 시작·중지·재시작·삭제합니다. 포트 표시를 누르면 `http://localhost:<포트>`가 열리고,
  상세 화면에서 `docker run` 명령을 복사할 수 있습니다(비밀 환경 변수는 `<비밀값>`).
- 볼륨 목록(쓰는 컨테이너 표시), 삭제, 쓰이지 않는 익명 볼륨 정리를 화면에서 할 수 있습니다. 볼륨을 지우면 안의 데이터가 사라집니다.
- 설정 › 정보에서 개인정보를 가린 진단 정보를 복사할 수 있습니다.

## 알아 둘 제한
- **게시한 포트(`-p 8080:80`)는 Windows의 `localhost`에서만 접속됩니다.** 같은 네트워크의 다른 PC에서는 접속할 수 없습니다.
  (엔진 포트 2375도 127.0.0.1에만 열립니다.)
- **Windows 경로 바인드 마운트**: `-v C:\Users\me\dir:/data`, `--mount type=bind,source=C:\...`, compose의 `./상대경로`는
  컨테이너 생성 요청에서 자동으로 `/mnt/c/...`로 바뀝니다(한글·공백 경로 포함). 단, `/mnt/c` 아래 파일은 WSL 파일 시스템보다 느리고,
  DB 데이터 폴더(postgres 등)는 권한 문제가 생길 수 있으니 이런 경우엔 named volume을 쓰세요.
- `host.docker.internal`은 기본 제공되지 않습니다. `--add-host=host.docker.internal:host-gateway`가 Windows 호스트를 가리키는지는 아직 확인하지 않았습니다.
- 컨테이너 생성, 이미지 빌드, 레지스트리 로그인, 네트워크 관리 화면은 없습니다(CLI를 쓰세요). Kubernetes, 확장, 자동 업데이트도 없습니다.
- Docker Desktop과 동시에 켜 두는 것은 권장하지 않습니다(같은 `docker` 명령이 어느 엔진을 쓰는지 헷갈립니다).
- Gorae를 종료하면 엔진과 함께 컨테이너도 멈춥니다(종료 후 다시 켜면 중지된 상태로 목록에 남습니다).

## 오프라인 PC에서 쓰기
설치 파일에는 엔진 배포판과 docker CLI가 들어 있어 인터넷 없이 설치·실행됩니다. 단, 아래는 PC에 미리 있어야 합니다.
- WSL2 기능과 가상화(없으면 오프라인에서는 Gorae가 해결할 수 없습니다. WSL 설치 파일(msi)을 따로 가져와야 합니다).
- WebView2(설치 파일에 WebView2 설치기를 넣어 빌드했다면 자동).
- 이미지는 `docker pull`이 안 되므로 인터넷이 되는 PC에서 옮겨 옵니다.
  ```
  docker pull nginx:latest
  docker save -o nginx.tar nginx:latest        # 인터넷이 되는 PC
  docker load -i nginx.tar                      # 오프라인 PC
  ```

## 제거
"앱 및 기능"에서 Gorae를 제거하면 엔진을 멈추고 환경 변수·PATH·자동 시작 항목을 되돌립니다.
엔진 데이터(이미지·컨테이너·볼륨)를 함께 지울지 묻고, 기본값은 "지우지 않음"입니다.

## 개발
- 구성: `src-tauri/`(Rust, Tauri 2), `ui/`(React/TS/Tailwind), `tools/gorae-relay/`(배포판 안 중계기), `scripts/`.
- 배포판 이미지: `scripts/build-rootfs.ps1` → `dist\gorae-rootfs.tar` ([docs/rootfs.md](docs/rootfs.md)).
- 설치 파일: `scripts\build-installer.ps1` ([docs/installer.md](docs/installer.md)). **`-SkipBuild`를 쓰려면 먼저
  `node ui\node_modules\@tauri-apps\cli\tauri.js build --no-bundle`로 만든 exe여야 합니다.** 그냥 `cargo build --release`로 만든 exe는
  화면 파일이 들어 있지 않아 창이 비어 `127.0.0.1` 연결 오류가 납니다.
- 문서: [docs/engine.md](docs/engine.md), [docs/docker.md](docs/docker.md), [docs/ui.md](docs/ui.md),
  [docs/docker-integration.md](docs/docker-integration.md), [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md).
