# Gorae WSL 배포판(rootfs)과 엔진 연결 방식: 설계와 검증 기록

## 빌드 방법

| 환경 | 명령 | 결과 |
|---|---|---|
| Windows 개발 PC | `powershell -ExecutionPolicy Bypass -File scripts\build-rootfs.ps1` | `dist\gorae-rootfs.tar` |
| 리눅스(WSL 포함, root) | `sh scripts/build-rootfs.sh` (GNU tar 필요) | `dist/gorae-rootfs.tar` |

`build-rootfs.ps1`은 고정 버전 Alpine minirootfs로 임시 WSL 배포판 `gorae-build`를 만들고, 그 안에서
`build-rootfs.sh`를 실행한 뒤 배포판을 지운다. Docker Desktop이나 사용자의 다른 배포판은 쓰지 않는다.

`build-rootfs.sh`는 minirootfs를 리눅스 네이티브 파일시스템(`/tmp`)에 풀고 chroot 안의 apk로 패키지를 설치한다.
drvfs(`/mnt/d/...`)에서는 소유자/권한을 기록할 수 없어서 작업 폴더로 쓰지 않는다.
출력 tar는 `--numeric-owner --xattrs`로 묶는다. 빌드 시간은 약 30초, 크기는 약 203 MB(비압축)이다.

## 엔진 연결 방식

```
docker.exe ──TCP──▶ Gorae (Windows 127.0.0.1:2375)
                      │ 연결마다 wsl.exe -d gorae -u root --exec /usr/local/bin/gorae-relay
                      ▼ (표준입출력 파이프)
              gorae-relay ──▶ /var/run/docker.sock ──▶ dockerd (VM 안에 TCP 리스너 없음)
```

- dockerd 실행: `wsl.exe -d gorae -u root --exec /usr/bin/dockerd -H unix:///var/run/docker.sock`
  (Gorae가 이 프로세스를 붙들고 있는다. 프로세스가 없으면 WSL이 배포판을 내린다.)
- Windows 쪽 `127.0.0.1:<포트>`는 Gorae가 직접 열고, 연결마다 위 명령으로 gorae-relay를 띄워 표준입출력을 중계한다.
  클라이언트가 송신을 닫으면(half-close) 소켓의 쓰기 쪽만 닫고, 엔진 응답은 끝까지 전달한다.
- 반대로 엔진이 먼저 연결을 닫으면 gorae-relay는 stdin이 열려 있어도 바로 종료한다. wsl.exe는 자식 프로세스가 끝나야 stdout EOF를
  Windows에 알려 주기 때문이다.
- `wsl.exe --exec`는 `/sbin`을 PATH에서 찾지 못하므로(`execvpe(apk) failed`) 실행 파일은 항상 절대 경로로 준다.

### 이 방식을 택한 이유: WSL localhost 포워딩의 half-close 버그

처음에는 dockerd를 VM 안 `127.0.0.1:2375`에 열고 WSL의 localhost 포워딩(`wslrelay`)에 맡겼다. 이렇게 하면 Windows CLI에서
`docker run`, `docker exec`의 **출력이 전혀 오지 않는다**. 종료 코드는 별도 API(`/wait`)로 받으므로 0으로 정상 표시된다.
`docker logs` 같은 일반 HTTP 스트림은 정상이다.

docker CLI는 attach/exec 연결(HTTP Upgrade로 하이재킹한 원시 TCP)에서 stdin이 끝나면 송신 방향만 닫는다(CloseWrite).
wslrelay는 이것을 연결 전체 종료로 처리해서 이후 컨테이너 출력을 버린다. docker와 무관한 TCP 시험으로 확인했다.
VM 안에 "연결 즉시 `before-eof`, 클라이언트 EOF 후 `after-eof`"를 보내는 서버를 두고, Windows에서 송신 방향만 닫은 뒤 읽었다.

| 경로 | half-close 후 읽기 |
|---|---|
| Windows `127.0.0.1` → wslrelay → VM `127.0.0.1` | ❌ 0바이트(연결 전체가 닫힘) |
| Windows → VM eth0 IP 직접 | ✅ `after-eof` 수신 |
| Windows 프로세스 ↔ `wsl.exe` 표준입출력 파이프 | ✅ stdin을 닫은 뒤에도 stdout 수신 |
| (대조) Windows 자체 루프백, WSL 미사용 | ✅ `after-eof` 수신 → 이 PC 고유 문제가 아님 |

WSL 저장소에 이 문제의 수정 PR이 있으나 2026-12-14 현재 병합되지 않았다
([#41458](https://github.com/microsoft/WSL/pull/41458), [#41342](https://github.com/microsoft/WSL/pull/41342)).
최신 정식 WSL 3.0.5(이 PC의 버전)에도 해당한다. Windows 10은 NAT 모드만 지원하므로 mirrored 모드로 피할 수도 없다.

검토한 다른 방식과 택하지 않은 이유:
- VM eth0 IP로 직접 TCP 중계: 가장 빠르지만 IP가 부팅마다 바뀌고, 사내 VPN이 WSL 내부망 경로를 막으면 끊긴다.
- 단일 `wsl.exe` 위에서 연결 다중화: 빠르고 견고하지만 VM 안 헬퍼를 직접 만들어야 해서 가장 복잡하다.

### VM 안 중계 도구: gorae-relay (socat에서 교체)

처음에는 socat을 썼지만 2단계 종단 간 시험에서 문제가 드러나 직접 만든 `gorae-relay`로 바꿨다.

- 증상: 엔진이 먼저 연결을 닫아도(예: `GET /_ping`, `Connection: close`) 클라이언트가 응답 끝(EOF)을 받지 못한다.
  Windows 쪽 `docker run -i alpine echo hi`는 `hi`를 출력한 뒤에도 15초 넘게 끝나지 않았다(stdin을 열어 둔 경우).
- 원인: `wsl.exe`는 배포판 안 프로세스가 **종료**해야 stdout EOF를 Windows에 알린다(stdout만 닫는 대조 시험에서도 프로세스 종료까지 EOF가 안 옴).
  socat은 stdin이 열려 있는 동안 엔진 쪽 EOF 뒤에도 끝나지 않는다. `STDIO`, `STDIN!!STDOUT,shut-close` 등 옵션 변형도 모두 같았다.
- 해결: `tools/gorae-relay`. 규칙은 둘뿐이다. stdin EOF → 소켓 쓰기 쪽만 닫고 응답은 끝까지 전달(half-close),
  엔진 EOF → 즉시 종료. 시험: `docker run -i`가 약 1~4초(컨테이너 실행 시간)에 끝난다.
- `docker system dial-stdio`는 같은 문제가 없지만 연결당 31 MB라 채택하지 않았다.

| 도구 | VM 메모리(연결당 RSS) | `wsl.exe` 실행~첫 응답 |
|---|---|---|
| `socat` (채택) | 2.5 MB | 90 ms |
| `docker system dial-stdio` | 31 MB | 114 ms |

Windows 쪽 `wsl.exe`는 연결당 private 메모리 약 1.4 MB.

### 지연 시간 (풀 없이 연결마다 wsl.exe 실행)

| 명령 (Windows CLI, 중계 경유) | 평균 | 참고 |
|---|---|---|
| `docker ps` | 203 ms | 연결 1개 |
| `docker version` | 250 ms | |
| `docker run --rm alpine true` | 809 ms | VM 안에서 직접 실행하면 579 ms(`wsl.exe` 실행 약 180 ms 포함) |

추가 시간은 거의 연결마다 `wsl.exe`를 새로 띄우는 비용(첫 바이트까지 약 90~100 ms)이다. 2단계에서 미리 띄워 둔 연결을
꺼내 쓰는 풀로 줄인다. 풀의 연결은 dockerd에 미리 붙어 있으므로, dockerd가 요청 없는 연결을 닫는 시간(ReadHeaderTimeout)에
맞춰 교체해야 한다. 정확한 값은 2단계에서 실측한다.

## 패키지 선정

| 패키지 | 이유 |
|---|---|
| `docker-engine` | dockerd, docker-proxy, docker-init. containerd, runc, iptables(ip6tables 포함), tini-static, ca-certificates를 의존성으로 함께 설치한다 |
| `docker-cli` | 배포판 안에서의 진단용(`wsl -d gorae -- docker ...`). 약 34 MB |
| `pigz` | dockerd가 이미지 레이어를 풀 때 `unpigz`를 자동으로 써서 pull이 빨라진다. 160 KB |
| (`gorae-relay`) | 패키지가 아니라 `tools/gorae-relay`(표준 라이브러리만 쓰는 Rust, 약 320 KB)를 rootfs 빌드 중 Alpine의 rust로 빌드해 `/usr/local/bin`에 넣는다. 빌드 도구는 임시 패키지로 설치했다 지운다 |

넣지 않은 것: `docker-cli-buildx`(Windows 쪽 CLI에 번들), `iptables-legacy`(WSL 커널 6.18에서 nf_tables 백엔드가 동작함),
`nftables`(아래 경고 참고, 동작에는 불필요), `e2fsprogs` 등 파일시스템 도구, OpenRC 서비스 스크립트 활용(쓰지 않음).

## `/etc/wsl.conf` (`rootfs/etc/wsl.conf`)

- `automount.enabled=true`: `/mnt/c` 등 드라이브 자동 마운트. 바인드 마운트에 필요하다. `metadata` 옵션은 넣지 않는다.
- `mountFsTab=false`, `systemd=false`
- `interop.enabled=false`, `appendWindowsPath=false`: 배포판 안에서 Windows 실행 파일을 실행하지 않는다.
- `network.hostname=gorae`, 기본 사용자 `root`

## `/etc/docker/daemon.json` (`rootfs/etc/docker/daemon.json`)

- `hosts`는 넣지 않는다. 앱이 명령줄 `-H`로 넘기므로, 설정 파일에도 있으면 dockerd가 충돌 오류로 시작하지 않는다.
- `userland-proxy: true` (기본값이지만 명시). 근거는 아래.
- `storage-driver: overlay2`, json-file 로그 10 MB × 3개 제한, `features.buildkit: true`.

### userland-proxy를 켜는 이유

Docker 29에서는 userland-proxy를 꺼도 dockerd가 `0.0.0.0:<포트>` LISTEN 소켓을 직접 잡아 포트를 예약하므로,
WSL localhost 포워딩이 IPv4(`127.0.0.1`)는 넘겨준다. 그러나 IPv6 리스너가 없어 Windows `[::1]`은 거부된다.
userland-proxy를 켜면 `docker-proxy`가 `0.0.0.0`과 `::` 양쪽에 리슨해서 Windows `127.0.0.1`과 `::1` 모두 포워딩된다.
브라우저의 `localhost`는 `::1`을 먼저 시도할 수 있으므로 켜 둔다.

## 검증 결과 (2026-12-14, Windows 10 22H2, WSL 3.0.5, 커널 6.18.58.1, Docker Desktop 종료 상태)

### 배포판과 엔진

| 항목 | 결과 |
|---|---|
| `build-rootfs.ps1` 빌드 | ✅ 약 30초, 임시 배포판 자동 삭제 |
| `wsl --import gorae %LOCALAPPDATA%\gorae\wsl ...` (한글 사용자 경로) | ✅ 약 3초, `ext4.vhdx` 약 270 MB |
| wsl.conf 반영 | ✅ hostname `gorae`, root, `/mnt/c` 9p 마운트(metadata 없음), Windows PATH 없음, 배포판 안에서 `cmd.exe` 실행 차단 |
| cgroup | ✅ cgroup v2 단일 계층(`/sys/fs/cgroup`), 컨트롤러 cpuset cpu io memory hugetlb pids rdma |
| iptables | ✅ `iptables v1.8.13 (nf_tables)`, nat 테이블 동작 |
| dockerd 기동 (유닉스 소켓 전용) | ✅ 배포판 정지 상태에서 시작해 중계 경유 `/_ping` OK까지 약 1.4초. VM 안 TCP 리스너 없음 |
| 컨테이너 DNS (`nslookup`) | ✅ |
| `-v /mnt/c/Users/이상훈/...:/data` (한글 폴더·파일명) | ✅ 읽기/쓰기, 컨테이너가 쓴 파일이 Windows에서 보임 |
| Windows CLI `-v C:\Users\...:/data`, `-v C:/Users/...:/data` | ❌ `invalid mode: /data` (dockerd가 콜론으로 분리). 8단계에서 해결 |
| `/mnt/wsl`에 Docker Desktop 흔적 | ✅ 없음 (`resolv.conf`만) |
| `wsl -t gorae` | ✅ dockerd 보유 `wsl.exe` 종료, 퍼블리시 포트 리스너 사라짐 |

### Windows CLI (Docker Desktop의 docker.exe 29.8.2, 빈 설정 폴더) → Gorae 중계 프로토타입

| 항목 | wslrelay 경유(이전 방식) | Gorae 중계 |
|---|---|---|
| `docker version` (Client/Server) | ✅ | ✅ |
| `run --rm hello-world` 출력 | ❌ 0줄 | ✅ |
| `sleep 2; echo` 지연 출력 | ❌ | ✅ |
| `exec` 출력 | ❌ | ✅ |
| `-i` 표준입력 왕복 | ❌ | ✅ |
| 20만 줄 출력 | - | ✅ 1.9초, 누락 없음 |
| 종료 코드 전달 (`exit 3`) | ✅ | ✅ |
| `compose up` 서비스 2개 + 로그 출력 + 서비스 간 통신 | - | ✅ |
| `build` (buildx 0.37.2) `RUN --mount=type=cache` 캐시 유지 | - | ✅ 두 번째 빌드에서 이전 캐시 확인 |
| Windows 쪽 2375 리스너 | wslrelay `127.0.0.1` | Gorae `127.0.0.1`만 |

### 포트 퍼블리시 (`-p 8080:80`)

| 항목 | 결과 |
|---|---|
| Windows `localhost`, `127.0.0.1`, `[::1]` (userland-proxy=true) | ✅ 모두 HTTP 200 |
| 같은 시험, userland-proxy=false | ⚠️ `127.0.0.1`만 됨, `[::1]` 연결 거부 |
| Windows 쪽 리스너 | wslrelay가 `127.0.0.1`, `::1`에만 리슨 |

## 엔진 데이터 위치와 디스크 용량

배포판 VHD(`ext4.vhdx`)에 이미지·컨테이너·볼륨이 모두 쌓인다. 기본 위치는 `%LOCALAPPDATA%\gorae\wsl`(C:)이고,
C: 용량이 부족한 PC를 위해 위치를 바꿀 수 있게 한다(설정 `data_dir`, 5단계 Settings와 7단계 인스톨러에서 선택).

| 작업 | 명령 | 실측 (2026-12-14, WSL 3.0.5) |
|---|---|---|
| 위치 이동 | `wsl --manage gorae --move D:\gorae\wsl` (배포판 정지 상태) | ✅ 369 MB VHD 2.9초. 이미지 유지, 엔진 정상 |
| 스파스 VHD | `wsl --manage gorae --set-sparse true` | ⚠️ WSL이 "실험적 기능"이라고 경고. 1 GB 이미지 삭제 + `fstrim` + 배포판 정지 후에도 실제 점유 크기가 줄지 않음(1144 MB) |
| VHD 압축 | `wsl --manage gorae --compact` (배포판 정지, **스파스가 아니어야 함**) | ✅ 1154 MB → 417 MB, 12.9초. 이미지 유지 |

스파스 상태에서는 `--compact`가 `ERROR_VIRTUAL_DISK_LIMITATION`으로 거부된다. 그래서 스파스는 쓰지 않고,
이미지를 지운 뒤 공간을 돌려받는 "디스크 정리"(엔진 실행 중 `fstrim /` → 엔진 정지 → `--compact` → 재시작)를 제공한다.
이 PC의 개발용 `gorae` 배포판은 `D:\gorae\wsl`에 있다.

## Docker Desktop과 동시 실행 (Docker Desktop 4.94.0 / 엔진 29.8.2)

| 항목 | 결과 |
|---|---|
| 두 엔진 동시 기동 | ✅ 각자 동작. Docker Desktop은 `\\.\pipe\docker_engine`, Gorae는 `127.0.0.1:2375`. hello-world 정상 |
| 내부 네트워크 | ✅ gorae 배포판에서 Docker Desktop의 인터페이스가 보이지 않고, `docker0`(172.17.0.0/16)도 충돌하지 않음 |
| 같은 호스트 포트, **Gorae가 먼저** | ⚠️ Docker Desktop 컨테이너도 **오류 없이** 시작됨. Windows `localhost`/`127.0.0.1`/`[::1]`은 Gorae로, Docker Desktop은 Windows `::`(모든 주소)에 리슨하므로 다른 PC에서는 Docker Desktop으로 감 → 조용히 엇갈림 |
| 같은 호스트 포트, **Docker Desktop이 먼저** | ❌ Gorae 쪽 `docker run -p`가 `failed to bind host port 0.0.0.0:8080/tcp: address already in use`로 실패. Docker Desktop의 포트가 같은 WSL VM 안에서도 점유되기 때문 |

6단계 충돌 경고 화면에서는 "Docker Desktop이 실행 중이면 퍼블리시 포트가 겹칠 수 있고, 먼저 연 쪽이 우선하거나 조용히 엇갈린다"를 안내한다.

## 알려진 한계와 관찰

- **퍼블리시 포트는 Windows 로컬에서만 접속된다**: Docker Desktop은 Windows의 모든 인터페이스(0.0.0.0)에 열어 같은 네트워크의
  다른 PC에서도 접속되지만, Gorae(WSL NAT 모드)에서는 다른 PC에서 접속되지 않는다.
- **퍼블리시 포트는 여전히 wslrelay를 거친다**: HTTP처럼 일반적인 프로토콜은 문제없지만, half-close에 의존하는 프로토콜은
  컨테이너 포트로 접속할 때 위와 같은 문제를 겪을 수 있다. 엔진 API와 달리 Gorae가 중계하지 않는다.
- **`Failed to find nft tool` 경고**: iptables 백엔드에서 dockerd가 이전 nftables 규칙을 지우려다 내는 경고다. 동작에는 영향이 없다.
- **비 TLS TCP 경고 해소**: 처음 방식(`-H tcp://127.0.0.1:2375`)에서는 Docker 29가 "향후 버전에서는 시작 실패" 경고를 냈다.
  유닉스 소켓 전용으로 바꾸면서 이 위험이 없어졌다.
- **Windows에서 닫힌 포트 접속은 약 2초 걸린다**: Windows TCP 스택은 RST를 받아도 재시도하므로 즉시 거부되지 않는다.
  헬스체크(`/_ping`) 타임아웃과 재시도 간격을 정할 때 고려한다(2단계).
- **wsl.exe 출력 인코딩**: `WSL_UTF8=1` 환경변수를 주면 `wsl.exe` 자체 메시지가 UTF-8로 나온다. 주지 않으면 UTF-16LE.
  리눅스 프로그램의 출력은 항상 그대로(UTF-8) 전달된다.
- **PowerShell 5.1 인자 전달**: 네이티브 프로그램 인자 안의 큰따옴표가 깨지므로, 배포판 안 명령은 `--exec`로
  인자를 하나씩 넘기거나 스크립트 파일로 실행한다. BOM 없는 UTF-8 `.ps1`의 한글은 cp949로 잘못 읽힌다.
- **VM 메모리**: WSL VM 전체 메모리 한도는 기본값(호스트의 50%, 이 PC에서 약 7.9 GB)이다. `.wslconfig`는 건드리지 않는다.
