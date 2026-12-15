# 외부 구성 요소 (버전, 출처, 체크섬)

Gorae가 내려받아 쓰는 외부 바이너리는 모두 버전을 고정하고, 여기에 출처와 체크섬을 기록한다.
값을 바꿀 때는 해당 스크립트와 이 문서를 함께 수정한다.

## Alpine Linux minirootfs (WSL 배포판 `gorae`의 기반)

| 항목 | 값 |
|---|---|
| 버전 | 3.25.0 (x86_64, 2026-12-03 릴리스) |
| 파일 | `alpine-minirootfs-3.25.0-x86_64.tar.gz` |
| URL | https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/x86_64/alpine-minirootfs-3.25.0-x86_64.tar.gz |
| SHA-256 | `2ca566adec81d9e0002c2a50366c3a139236bfc9b5763165fd02809613bab568` |
| 체크섬 출처 | https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/x86_64/latest-releases.yaml |
| 고정 위치 | `scripts/build-rootfs.sh` 상단 (`build-rootfs.ps1`은 이 값을 읽어 씀) |

## rootfs에 설치되는 Alpine 패키지

저장소는 `v3.25/main`, `v3.25/community`로 고정한다. Alpine 안정 브랜치는 보안 패치가 나오면 같은 브랜치 안에서
패키지 리비전이 올라가고 이전 리비전은 미러에서 사라지므로, 개별 패키지의 정확한 버전은 고정할 수 없다.
대신 빌드할 때마다 실제 설치된 버전을 `dist/gorae-rootfs.manifest.txt`에 기록한다.
패키지 서명은 apk가 minirootfs에 들어 있는 Alpine 키(`alpine-keys`)로 검증한다.

2026-12-14 빌드 기준 (`dist/gorae-rootfs.tar` SHA-256 `165e830bf3271d71bac07844430bd5616a7783647a2e8bd453d90911aa0828fe`, 202.6 MB):

| 패키지 | 버전 | 라이선스 |
|---|---|---|
| docker-engine | 29.10.2-r0 | Apache-2.0 |
| docker-cli | 29.10.2-r0 | Apache-2.0 |
| containerd | 2.4.3-r0 | Apache-2.0 |
| runc | 1.6.0-r0 | Apache-2.0 |
| tini-static (docker-init) | 0.19.0-r3 | MIT |
| iptables (+libxtables) | 1.8.13-r0 | GPL-2.0-or-later |
| libnftnl | 1.3.2-r0 | GPL-2.0-or-later |
| libmnl | 1.0.5-r2 | LGPL-2.1-or-later |
| libseccomp | 2.6.2-r0 | LGPL-2.1-or-later |
| libpathrs | 0.2.6-r0 | MPL-2.0 OR LGPL-3.0-or-later |
| libgcc | 15.2.0-r9 | GPL-2.0-or-later AND LGPL-2.1-or-later (런타임 예외) |
| ca-certificates (+bundle) | 20261020-r0 | MPL-2.0 AND MIT |
| pigz | 2.8-r1 | Zlib |
| openssl (libcrypto3, libssl3) | 3.5.10-r0 | Apache-2.0 |
| busybox (+binsh, ssl_client) | 1.38.0-r9 | GPL-2.0-only |
| musl, musl-utils | 1.2.6-r7 | MIT (musl-utils 일부 BSD-2-Clause, GPL-2.0-or-later) |
| apk-tools, libapk | 3.0.12-r0 | GPL-2.0-only |
| alpine-baselayout(-data) | 3.8.0-r0 | GPL-2.0-only |
| alpine-keys / alpine-release | 2.6-r0 / 3.25.0-r0 | MIT |
| scanelf | 1.3.11-r0 | GPL-2.0-only |
| zlib | 1.4-r0 | Zlib |

GPL/LGPL 패키지의 소스는 Alpine aports(https://gitlab.alpinelinux.org/alpine/aports, `3.25-stable` 브랜치)의
빌드 레시피와 각 업스트림 소스 아카이브로 얻을 수 있다. 배포판 안에는 라이선스 파일이 없다(확인: `/usr/share/licenses` 없음). 그래서 설치 폴더의 `licenses\`에 별도로 넣는다(아래 "라이선스 전문").

## Windows용 docker CLI / buildx / compose

`scripts/fetch-docker-cli.ps1`이 내려받아 `dist\cli`에 배치한다(`docker.exe`, `cli-plugins\docker-buildx.exe`, `cli-plugins\docker-compose.exe`).
다운로드 파일은 `dist\cache\cli`에 보관하고, 체크섬이 다르면 파일을 지우고 중단한다(불일치 동작은 2026-12-15에 잘못된 값으로 실제 확인).

| 구성 요소 | 버전 | 라이선스 | URL | SHA-256 | 체크섬 출처 |
|---|---|---|---|---|---|
| docker CLI | 29.10.2 (엔진과 같은 버전) | Apache-2.0 | https://download.docker.com/win/static/stable/x86_64/docker-29.10.2.zip (안의 `docker/docker.exe`만 사용) | `3438bfa948dbdc580c02d2f8679589a3ff18876192ee5ec999275b27a67b54bf` (zip) | Docker가 게시하지 않음. 공식 URL에서 받은 파일의 해시를 2026-12-15에 기록해 고정 |
| docker buildx | v0.39.1 | Apache-2.0 | https://github.com/docker/buildx/releases/download/v0.39.1/buildx-v0.39.1.windows-amd64.exe | `4a665d2c71f6f87a42313cb8847b8e834e2dfb1626a1b57fcdbaacf41a6c8387` | 릴리스의 `checksums.txt`에 Windows 실행 파일이 없어 위와 같은 방식으로 고정 |
| docker compose | v5.8.1 | Apache-2.0 | https://github.com/docker/compose/releases/download/v5.8.1/docker-compose-windows-x86_64.exe | `7a0e8c884521adfb5dbf7c6250f89172cd7f5cb68ce284c401cc3fe1a116f988` | 릴리스의 `docker-compose-windows-x86_64.exe.sha256`와 일치 |

docker CLI 압축 파일의 `dockerd.exe`, `containerd-shim-runhcs-v1.exe`는 Windows 컨테이너용이라 쓰지 않는다.
첫 번째·두 번째는 게시된 체크섬이 없어서 "처음 받을 때의 해시"를 고정한 것이다(변조 여부를 이 값으로 증명하지는 못하고, 이후에 값이 바뀌면 알아챌 수 있다).

## 설치 파일 제작 도구 (7단계)

| 구성 요소 | 버전 | 라이선스 | 출처 | SHA-256 | 비고 |
|---|---|---|---|---|---|
| Inno Setup | 7.1.1 | Inno Setup License | `scripts/install-innosetup.ps1`이 받아 `tools\innosetup`(gitignore)에 설치 | `8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0` | 서명자 CN=Pyrsys B.V. 도 확인. 빌드 도구이며 설치 파일에는 들어가지 않음 |
| WebView2 Runtime 독립 설치기 (선택 동봉) | 1.3.327.23 | Microsoft 소프트웨어 사용 조건 | https://go.microsoft.com/fwlink/p/?LinkId=2124701 (`MicrosoftEdgeWebView2RuntimeInstallerX64.exe`, 295,406,344 바이트) | `00e9d4b9a1fc262393234092f4aa5ec565479caed2801d2df01634a7429674eb` | 서명자 Microsoft Corporation 확인. 항상 최신을 가리키는 링크라 Microsoft가 갱신하면 해시가 달라지고, `build-installer.ps1`이 중단하며 안내한다 |

## 라이선스 전문과 소스 제공 안내 (`licenses\`)

`scripts/fetch-licenses.ps1`이 `dist\licenses`에 모으고 설치기가 `{app}\licenses`로 설치한다(`build-installer.ps1`이 자동 호출). 해시는 처음 받을 때(2026-12-15) 고정했다.

- 프로젝트별 `LICENSE`/`NOTICE`: moby(docker-v29.10.2), docker/cli(v29.10.2), buildx(v0.39.1), compose(v5.8.1), containerd(v2.4.3), runc(v1.6.0), tini(v0.19.0), musl(v1.2.6, kraj/musl 미러의 `COPYRIGHT`), busybox(1.38.0 소스 압축 파일의 `LICENSE`).
- 일반 라이선스 문서(`SPDX-*.txt`, SPDX 라이선스 목록의 `main` 브랜치 텍스트): Apache-2.0, GPL-2.0-only, LGPL-2.1-only, LGPL-3.0-only, MPL-2.0, MIT, Zlib, BSD-2-Clause, GCC-exception-3.1.
- `SOURCE.txt`: GPL/LGPL 패키지의 소스를 받을 수 있는 위치(Alpine aports 3.25-stable, 업스트림)와, 빌드 때 `gorae-rootfs.manifest.txt`에서 읽은 실제 패키지 목록. **소스 파일 자체는 동봉하지 않고 위치만 안내한다(결정, 2026-12-15).**
- 한계: 패키지별 `LICENSE`를 모두 따로 받은 것은 아니다. iptables, libnftnl, libmnl, libseccomp, apk-tools, pigz, openssl, ca-certificates, libpathrs 등은 일반 라이선스 문서로 갈음했다(저작권 표기 줄은 포함되지 않음). `gorae.exe`가 정적으로 포함한 Rust 크레이트·npm 패키지와 `gorae-relay`의 Rust 표준 라이브러리의 라이선스 고지는 아직 만들지 않았다.
