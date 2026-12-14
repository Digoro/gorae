#!/bin/sh
# Gorae 전용 WSL 배포판의 rootfs(tar)를 만든다.
#
# 리눅스(WSL 포함)에서 root로 실행한다. 결과: dist/gorae-rootfs.tar
#   sudo sh scripts/build-rootfs.sh
# Windows 개발 PC에서는 scripts/build-rootfs.ps1이 임시 Alpine 배포판을 만들어 이 스크립트를 실행한다.
#
# 필요 도구: wget 또는 curl, sha256sum, GNU tar, chroot, mount
#
# 환경변수로 바꿀 수 있는 값:
#   OUT_DIR       결과물 폴더 (기본: <저장소>/dist)
#   WORK_DIR      작업 폴더. 리눅스 네이티브 파일시스템이어야 한다 (기본: /tmp/gorae-rootfs-build)
#   ALPINE_MIRROR Alpine 미러 (기본: https://dl-cdn.alpinelinux.org/alpine)

set -eu

# ---------------------------------------------------------------------------
# 고정 버전. 바꿀 때는 docs/THIRD_PARTY.md도 함께 갱신한다.
# 체크섬 출처: https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/x86_64/latest-releases.yaml
ALPINE_BRANCH=v3.25
ALPINE_VERSION=3.25.0
ALPINE_ARCH=x86_64
MINIROOTFS_SHA256=2ca566adec81d9e0002c2a50366c3a139236bfc9b5763165fd02809613bab568

# 설치할 패키지. 이유는 docs/rootfs.md 참고.
#   docker-engine : dockerd, docker-proxy, docker-init (containerd, runc, iptables, tini-static, ca-certificates를 의존성으로 설치)
#   docker-cli    : 배포판 안에서의 진단용 docker 명령
#   pigz          : 이미지 레이어 압축 해제 가속 (dockerd가 unpigz를 자동 사용)
#   (중계기 gorae-relay는 패키지가 아니라 tools/gorae-relay를 빌드해 넣는다. 아래 3-1)
PACKAGES="docker-engine docker-cli containerd runc iptables ca-certificates tini-static pigz"
# ---------------------------------------------------------------------------

MIRROR=${ALPINE_MIRROR:-https://dl-cdn.alpinelinux.org/alpine}
SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
REPO_DIR=$(cd "$SCRIPT_DIR/.." && pwd)
OUT_DIR=${OUT_DIR:-$REPO_DIR/dist}
WORK_DIR=${WORK_DIR:-/tmp/gorae-rootfs-build}
ROOT="$WORK_DIR/rootfs"
TARBALL="alpine-minirootfs-$ALPINE_VERSION-$ALPINE_ARCH.tar.gz"
OUT_TAR="$OUT_DIR/gorae-rootfs.tar"

log() { printf '[build-rootfs] %s\n' "$*"; }
die() { printf '[build-rootfs] 오류: %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" = 0 ] || die "root로 실행해야 합니다."
command -v sha256sum >/dev/null || die "sha256sum이 없습니다."
command -v chroot >/dev/null || die "chroot가 없습니다."
tar --version 2>/dev/null | grep -q 'GNU tar' || die "GNU tar가 필요합니다. (Alpine: apk add tar)"

download() {
    if command -v curl >/dev/null; then
        curl -fsSL -o "$2" "$1"
    elif command -v wget >/dev/null; then
        wget -q -O "$2" "$1"
    else
        die "wget 또는 curl이 필요합니다."
    fi
}

cleanup() {
    # chroot용으로 마운트한 것을 반드시 해제한다.
    for m in "$ROOT/proc" "$ROOT/sys" "$ROOT/dev"; do
        if grep -q " $m " /proc/mounts 2>/dev/null; then
            umount -l "$m" || true
        fi
    done
}
trap cleanup EXIT INT TERM

# 1. minirootfs 다운로드와 체크섬 검증 (받아 둔 파일이 있으면 재사용)
mkdir -p "$WORK_DIR" "$OUT_DIR"
if [ ! -f "$WORK_DIR/$TARBALL" ]; then
    log "다운로드: $MIRROR/$ALPINE_BRANCH/releases/$ALPINE_ARCH/$TARBALL"
    download "$MIRROR/$ALPINE_BRANCH/releases/$ALPINE_ARCH/$TARBALL" "$WORK_DIR/$TARBALL.part"
    mv "$WORK_DIR/$TARBALL.part" "$WORK_DIR/$TARBALL"
fi
echo "$MINIROOTFS_SHA256  $WORK_DIR/$TARBALL" | sha256sum -c - >/dev/null \
    || { rm -f "$WORK_DIR/$TARBALL"; die "minirootfs 체크섬 불일치"; }
log "minirootfs 체크섬 확인: $MINIROOTFS_SHA256"

# 2. 깨끗한 작업 폴더에 압축 해제
cleanup
rm -rf "$ROOT"
mkdir -p "$ROOT"
tar -xzf "$WORK_DIR/$TARBALL" -C "$ROOT" --numeric-owner

# 3. chroot 안에서 패키지 설치. 저장소는 고정 브랜치만 쓴다.
cat > "$ROOT/etc/apk/repositories" <<EOF
$MIRROR/$ALPINE_BRANCH/main
$MIRROR/$ALPINE_BRANCH/community
EOF
cp /etc/resolv.conf "$ROOT/etc/resolv.conf"
mount -t proc proc "$ROOT/proc"
mount --rbind /sys "$ROOT/sys"
mount --rbind /dev "$ROOT/dev"

log "패키지 설치: $PACKAGES"
chroot "$ROOT" /sbin/apk upgrade --no-cache
# shellcheck disable=SC2086
chroot "$ROOT" /sbin/apk add --no-cache $PACKAGES

DOCKER_VERSION=$(chroot "$ROOT" /sbin/apk info -e -v docker-engine | sed 's/^docker-engine-//')

# 3-1. gorae-relay 빌드. 빌드 도구(rust, cargo)는 임시 패키지로 설치했다가 지운다(rootfs에 남기지 않음).
log "gorae-relay 빌드"
chroot "$ROOT" /sbin/apk add --no-cache --virtual .gorae-build rust cargo
RUST_VERSION=$(chroot "$ROOT" /sbin/apk info -e -v rust | sed 's/^rust-//')
mkdir -p "$ROOT/tmp/gorae-relay"
cp -r "$REPO_DIR/tools/gorae-relay/Cargo.toml" "$REPO_DIR/tools/gorae-relay/src" "$ROOT/tmp/gorae-relay/"
chroot "$ROOT" /bin/sh -c 'cd /tmp/gorae-relay && /usr/bin/cargo build --release --target-dir /tmp/gorae-relay/target'
install -d -m 0755 "$ROOT/usr/local/bin"
install -m 0755 "$ROOT/tmp/gorae-relay/target/release/gorae-relay" "$ROOT/usr/local/bin/gorae-relay"
chroot "$ROOT" /sbin/apk del .gorae-build
rm -rf "$ROOT/tmp/gorae-relay" "$ROOT/root/.cargo"

chroot "$ROOT" /sbin/apk info -v | sort > "$OUT_DIR/gorae-rootfs.manifest.txt"
echo "gorae-relay (built with rust-$RUST_VERSION)" >> "$OUT_DIR/gorae-rootfs.manifest.txt"
cleanup

# 4. Gorae 설정 파일 배치
install -m 0644 "$REPO_DIR/rootfs/etc/wsl.conf" "$ROOT/etc/wsl.conf"
install -d -m 0755 "$ROOT/etc/docker"
install -m 0644 "$REPO_DIR/rootfs/etc/docker/daemon.json" "$ROOT/etc/docker/daemon.json"

BUILD_DATE=$(date -u +%Y-%m-%dT%H:%M:%SZ)
cat > "$ROOT/etc/gorae-release" <<EOF
GORAE_ROOTFS_ALPINE=$ALPINE_VERSION
GORAE_ROOTFS_DOCKER=$DOCKER_VERSION
GORAE_ROOTFS_BUILD_DATE=$BUILD_DATE
EOF

# 5. 정리: resolv.conf는 WSL이 부팅 때 생성한다. 캐시와 임시 파일은 지운다.
rm -f "$ROOT/etc/resolv.conf"
rm -rf "$ROOT/var/cache/apk/"* "$ROOT/tmp/"* "$ROOT/root/.ash_history"

# 6. tar로 묶는다. 소유자는 숫자로 기록해서 빌드 호스트의 사용자 DB와 무관하게 한다.
log "tar 생성: $OUT_TAR"
tar -C "$ROOT" --numeric-owner --xattrs -cpf "$OUT_TAR.part" .
mv "$OUT_TAR.part" "$OUT_TAR"
( cd "$OUT_DIR" && sha256sum gorae-rootfs.tar > gorae-rootfs.tar.sha256 )

log "완료: Alpine $ALPINE_VERSION, docker-engine $DOCKER_VERSION"
log "크기: $(du -h "$OUT_TAR" | cut -f1)"
log "sha256: $(cut -d' ' -f1 "$OUT_DIR/gorae-rootfs.tar.sha256")"
