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
| socat | 1.8.1.3-r1 | GPL-2.0-only AND MIT AND OpenSSL |
| readline (socat 의존성) | 8.3.3-r1 | GPL-3.0-or-later |
| libncursesw, ncurses-terminfo-base (readline 의존성) | 6.6_p20261114-r0 | X11 |
| openssl (libcrypto3, libssl3) | 3.5.10-r0 | Apache-2.0 |
| busybox (+binsh, ssl_client) | 1.38.0-r9 | GPL-2.0-only |
| musl, musl-utils | 1.2.6-r7 | MIT (musl-utils 일부 BSD-2-Clause, GPL-2.0-or-later) |
| apk-tools, libapk | 3.0.12-r0 | GPL-2.0-only |
| alpine-baselayout(-data) | 3.8.0-r0 | GPL-2.0-only |
| alpine-keys / alpine-release | 2.6-r0 / 3.25.0-r0 | MIT |
| scanelf | 1.3.11-r0 | GPL-2.0-only |
| zlib | 1.4-r0 | Zlib |

GPL/LGPL 패키지의 소스는 Alpine aports(https://gitlab.alpinelinux.org/alpine/aports, `3.25-stable` 브랜치)의
빌드 레시피와 각 업스트림 소스 아카이브로 얻을 수 있다. 각 패키지의 라이선스 파일은 배포판 안 `/usr/share/licenses`가
아니라 Alpine 저장소의 `*-doc` 패키지에 있으므로, 설치 폴더에 넣을 라이선스 고지는 7단계 인스톨러 작업에서 정리한다.

## Windows용 docker CLI / buildx / compose

6단계(`scripts/fetch-docker-cli.ps1`)에서 추가한다.
