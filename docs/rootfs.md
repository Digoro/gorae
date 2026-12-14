# Gorae WSL 배포판(rootfs) 설계와 검증 기록

## 빌드 방법

| 환경 | 명령 | 결과 |
|---|---|---|
| Windows 개발 PC | `powershell -ExecutionPolicy Bypass -File scripts\build-rootfs.ps1` | `dist\gorae-rootfs.tar` |
| 리눅스(WSL 포함, root) | `sh scripts/build-rootfs.sh` (GNU tar 필요) | `dist/gorae-rootfs.tar` |

`build-rootfs.ps1`은 고정 버전 Alpine minirootfs로 임시 WSL 배포판 `gorae-build`를 만들고, 그 안에서
`build-rootfs.sh`를 실행한 뒤 배포판을 지운다. Docker Desktop이나 사용자의 다른 배포판은 쓰지 않는다.

`build-rootfs.sh`는 minirootfs를 리눅스 네이티브 파일시스템(`/tmp`)에 풀고 chroot 안의 apk로 패키지를 설치한다.
drvfs(`/mnt/d/...`)에서는 소유자/권한을 기록할 수 없어서 작업 폴더로 쓰지 않는다.
출력 tar는 `--numeric-owner --xattrs`로 묶는다. 빌드 시간은 약 30초, 크기는 약 201 MB(비압축)이다.

## 패키지 선정

| 패키지 | 이유 |
|---|---|
| `docker-engine` | dockerd, docker-proxy, docker-init. containerd, runc, iptables(ip6tables 포함), tini-static, ca-certificates를 의존성으로 함께 설치한다 |
| `docker-cli` | 배포판 안에서의 진단용(`wsl -d gorae -- docker ...`). 약 34 MB |
| `pigz` | dockerd가 이미지 레이어를 풀 때 `unpigz`를 자동으로 써서 pull이 빨라진다. 160 KB |

넣지 않은 것: `docker-cli-buildx`(Windows 쪽 CLI에 번들), `iptables-legacy`(WSL 커널 6.18에서 nf_tables 백엔드가 동작함),
`nftables`(아래 경고 참고, 동작에는 불필요), `e2fsprogs` 등 파일시스템 도구, OpenRC 서비스 스크립트 활용(쓰지 않음).

## `/etc/wsl.conf` (`rootfs/etc/wsl.conf`)

- `automount.enabled=true`: `/mnt/c` 등 드라이브 자동 마운트. 바인드 마운트에 필요하다. `metadata` 옵션은 넣지 않는다.
- `mountFsTab=false`, `systemd=false`
- `interop.enabled=false`, `appendWindowsPath=false`: 배포판 안에서 Windows 실행 파일을 실행하지 않는다.
- `network.hostname=gorae`, 기본 사용자 `root`

## `/etc/docker/daemon.json` (`rootfs/etc/docker/daemon.json`)

- `hosts`는 넣지 않는다. 앱이 명령줄 `-H`로 넘기므로, 설정 파일에도 있으면 dockerd가 충돌 오류로 시작하지 않는다.
- `userland-proxy: true` (기본값이지만 명시). 근거는 아래 검증 7번.
- `storage-driver: overlay2`, json-file 로그 10 MB × 3개 제한, `features.buildkit: true`.

## 검증 결과 (2026-12-14, Windows 10 22H2, WSL 3.0.5, 커널 6.18.58.1, Docker Desktop 종료 상태)

| # | 항목 | 결과 |
|---|---|---|
| 1 | `build-rootfs.ps1` 빌드 | ✅ 30초, 201.2 MB, 임시 배포판 자동 삭제 |
| 2 | `wsl --import gorae %LOCALAPPDATA%\gorae\wsl ...` (한글 사용자 경로) | ✅ 2.9초, `ext4.vhdx` 268 MB |
| 3 | wsl.conf 반영 | ✅ hostname `gorae`, root, `/mnt/c` 9p 마운트(metadata 없음), Windows PATH 없음, 배포판 안에서 `cmd.exe` 실행 차단 |
| 3 | cgroup | ✅ cgroup v2 단일 계층(`/sys/fs/cgroup`), 컨트롤러 cpuset cpu io memory hugetlb pids rdma |
| 3 | iptables | ✅ `iptables v1.8.13 (nf_tables)`, nat 테이블 동작 |
| 4 | `wsl -d gorae -u root --exec dockerd -H tcp://127.0.0.1:2375 --tls=false` | ✅ 약 1초 만에 `/_ping` OK |
| 5 | Windows 쪽 2375 리스너 | ✅ `wslrelay`가 `127.0.0.1`에만 리슨. LAN IP·WSL 가상 어댑터 IP로는 접속 불가 |
| 6 | 배포판 안 CLI `run --rm hello-world` | ✅ |
| 6 | Windows CLI `docker -H tcp://127.0.0.1:2375 version` | ✅ Client/Server 모두 표시 |
| 7 | `-p 8080:80 nginx` → Windows `localhost`, `127.0.0.1`, `[::1]` | ✅ 모두 HTTP 200 (userland-proxy=true) |
| 7 | 같은 시험, userland-proxy=false | ⚠️ `127.0.0.1`만 됨, `[::1]` 연결 거부 |
| 7 | 컨테이너 DNS (`nslookup`) | ✅ |
| 8 | `-v /mnt/c/Users/이상훈/...:/data` (한글 폴더·파일명) | ✅ 읽기/쓰기, 컨테이너가 쓴 파일이 Windows에서 보임 |
| 8 | Windows CLI `-v C:\Users\...:/data`, `-v C:/Users/...:/data` | ❌ `invalid mode: /data` (dockerd가 콜론으로 분리). 8단계에서 해결 |
| 9 | `/mnt/wsl`에 Docker Desktop 흔적 | ✅ 없음 (`resolv.conf`만) |
| 10 | `wsl -t gorae` | ✅ dockerd 보유 `wsl.exe` 종료, 2375/8080 리스너 사라짐 |
| - | **Windows CLI에서 `docker run`/`exec` 출력** | ❌ **출력이 전혀 오지 않음 (아래 "차단 이슈")** |

### userland-proxy를 켜는 이유

Docker 29에서는 userland-proxy를 꺼도 dockerd가 `0.0.0.0:<포트>` LISTEN 소켓을 직접 잡아 포트를 예약하므로,
WSL localhost 포워딩이 IPv4(`127.0.0.1`)는 넘겨준다. 그러나 IPv6 리스너가 없어 Windows `[::1]`은 거부된다.
userland-proxy를 켜면 `docker-proxy`가 `0.0.0.0`과 `::` 양쪽에 리슨해서 Windows `127.0.0.1`과 `::1` 모두 포워딩된다.
브라우저의 `localhost`는 `::1`을 먼저 시도할 수 있으므로 켜 둔다.

### Docker Desktop과 다른 점: 퍼블리시 포트는 Windows 로컬에서만 접속된다

`-p 8080:80`의 Windows 쪽 리스너는 `wslrelay`가 `127.0.0.1`/`::1`에만 연다. Docker Desktop은 Windows의 모든
인터페이스(0.0.0.0)에 열어 같은 네트워크의 다른 PC에서도 접속되지만, Gorae(WSL NAT 모드)에서는 다른 PC에서 접속되지 않는다.

## 차단 이슈: WSL localhost 포워딩이 TCP half-close를 지원하지 않음

**증상**: Windows의 docker CLI가 `tcp://127.0.0.1:2375`(wslrelay 경유)로 붙으면, `docker run`(attach)과 `docker exec`의
출력이 하나도 오지 않는다. 종료 코드는 별도 API(`/wait`)로 받아서 0으로 정상 표시된다. 반면 일반 HTTP 스트림인
`docker logs`는 정상이고, 같은 데몬에 배포판 안 CLI(VM 내부 루프백)로 붙으면 모두 정상이다.

**원인 확인**: docker와 무관한 TCP 시험. VM 안에 "연결 즉시 `before-eof`, 클라이언트 EOF 후 `after-eof`"를 보내는 서버를 두고
Windows에서 송신 방향만 닫은 뒤(`Shutdown(Send)`) 읽었다.

| 경로 | half-close 후 읽기 |
|---|---|
| Windows `127.0.0.1:9999` → wslrelay → VM `127.0.0.1:9999` | ❌ 0바이트(연결 전체가 닫힘) |
| Windows → VM eth0 IP `172.22.28.175:9998` 직접 | ✅ `after-eof` 수신 |
| Windows 프로세스 ↔ `wsl.exe` 표준입출력 파이프 | ✅ stdin을 닫은 뒤에도 stdout 수신 |

docker CLI는 attach/exec 연결(HTTP Upgrade로 하이재킹한 원시 TCP)에서 stdin이 끝나면 송신 방향을 닫는다(CloseWrite).
wslrelay가 이를 연결 전체 종료로 처리해서 이후의 컨테이너 출력이 버려진다. `docker run hello-world`의 출력,
`docker compose up`의 로그 출력, `docker exec`, `docker run -it`가 모두 영향을 받으므로 인수 조건을 만족할 수 없다.

해결 방식(Windows 쪽 127.0.0.1:2375를 Gorae가 직접 열고 VM으로 중계하는 방식 등)은 사용자 결정 후 2단계에 반영한다.

## 기타 관찰

- **비 TLS TCP 바인딩 경고**: Docker 29.10.2는 `-H tcp://...`를 TLS 없이 쓰면 "향후 버전에서는 시작 실패"라는
  DEPRECATION 경고를 낸다. `--tls=false`를 명시해도 현재 버전에서는 경고와 동작이 같다. 버전을 고정하므로 당장은 문제없지만,
  Docker Engine을 올릴 때 반드시 다시 확인해야 한다.
- **`Failed to find nft tool` 경고**: iptables 백엔드에서 dockerd가 이전 nftables 규칙을 지우려다 내는 경고다. 동작에는 영향이 없다.
- **Windows에서 닫힌 포트 접속은 약 2초 걸린다**: Windows TCP 스택은 RST를 받아도 재시도하므로 즉시 거부되지 않는다.
  헬스체크(`/_ping`) 타임아웃과 재시도 간격을 정할 때 고려한다(2단계).
- **wsl.exe 출력 인코딩**: `WSL_UTF8=1` 환경변수를 주면 `wsl.exe` 자체 메시지가 UTF-8로 나온다. 주지 않으면 UTF-16LE.
  리눅스 프로그램의 출력은 항상 그대로(UTF-8) 전달된다.
- **PowerShell 5.1 인자 전달**: 네이티브 프로그램 인자 안의 큰따옴표가 깨지므로, 배포판 안 명령은 `--exec`로
  인자를 하나씩 넘기거나 스크립트 파일로 실행한다. 앱(Rust)은 `--exec`와 인자 배열을 쓴다.
- **VM 메모리**: WSL VM 전체 메모리 한도는 기본값(호스트의 50%, 이 PC에서 약 7.9 GB)이다. `.wslconfig`는 건드리지 않는다.
