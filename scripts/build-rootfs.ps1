# Windows 개발 PC에서 Gorae rootfs(dist\gorae-rootfs.tar)를 빌드한다.
#
# 리눅스 환경이 없어도 되도록 고정 버전 Alpine minirootfs로 임시 WSL 배포판 'gorae-build'를 만들고,
# 그 안에서 scripts/build-rootfs.sh를 실행한 뒤 배포판을 삭제한다.
# Docker Desktop이나 기존 WSL 배포판(Ubuntu 등)은 사용하지도, 건드리지도 않는다.
#
# 사용법: powershell -ExecutionPolicy Bypass -File scripts\build-rootfs.ps1 [-KeepBuildDistro]

[CmdletBinding()]
param(
    # 빌드가 끝나도 임시 배포판을 지우지 않는다. (디버깅용)
    [switch]$KeepBuildDistro
)

$ErrorActionPreference = 'Stop'
# wsl.exe 자체 메시지를 UTF-16 대신 UTF-8로 받는다.
$env:WSL_UTF8 = '1'

$BuildDistro = 'gorae-build'
$RepoDir = Split-Path -Parent $PSScriptRoot
$CacheDir = Join-Path $RepoDir 'dist\cache'
$BuildVhdDir = Join-Path $RepoDir 'dist\wsl-build'
$ShScript = Join-Path $PSScriptRoot 'build-rootfs.sh'

function Write-Step([string]$Message) { Write-Host "[build-rootfs.ps1] $Message" }

# build-rootfs.sh에 고정된 값을 읽는다. 버전/체크섬은 한 곳(build-rootfs.sh)에서만 관리한다.
function Get-PinnedValue([string]$Name) {
    $line = Select-String -Path $ShScript -Pattern "^$Name=(.+)$" | Select-Object -First 1
    if (-not $line) { throw "build-rootfs.sh에서 $Name 값을 찾지 못했습니다." }
    return $line.Matches[0].Groups[1].Value.Trim()
}

# Windows 경로(D:\a\b)를 WSL automount 경로(/mnt/d/a/b)로 바꾼다.
function ConvertTo-WslPath([string]$Path) {
    $full = [IO.Path]::GetFullPath($Path)
    if ($full -notmatch '^([A-Za-z]):\\(.*)$') { throw "드라이브 문자 경로가 아닙니다: $full" }
    return '/mnt/' + $Matches[1].ToLower() + '/' + ($Matches[2] -replace '\\', '/')
}

function Test-DistroExists([string]$Name) {
    $names = & wsl.exe -l -q 2>$null | ForEach-Object { $_.Trim([char]0, ' ', "`r") } | Where-Object { $_ }
    return [bool]($names -contains $Name)
}

$branch = Get-PinnedValue 'ALPINE_BRANCH'
$version = Get-PinnedValue 'ALPINE_VERSION'
$arch = Get-PinnedValue 'ALPINE_ARCH'
$sha256 = Get-PinnedValue 'MINIROOTFS_SHA256'
$tarball = "alpine-minirootfs-$version-$arch.tar.gz"
$url = "https://dl-cdn.alpinelinux.org/alpine/$branch/releases/$arch/$tarball"
$tarballPath = Join-Path $CacheDir $tarball

if (Test-DistroExists $BuildDistro) {
    throw "WSL 배포판 '$BuildDistro'이(가) 이미 있습니다. 이전 빌드가 남긴 것이면 'wsl --unregister $BuildDistro' 후 다시 실행하세요."
}

# 1. 빌드용 minirootfs 다운로드와 체크섬 검증
New-Item -ItemType Directory -Force $CacheDir | Out-Null
if (-not (Test-Path $tarballPath)) {
    Write-Step "다운로드: $url"
    & curl.exe -fsSL -o "$tarballPath.part" $url
    if ($LASTEXITCODE -ne 0) { throw "다운로드 실패: $url" }
    Move-Item -Force "$tarballPath.part" $tarballPath
}
$actual = (Get-FileHash -Algorithm SHA256 $tarballPath).Hash.ToLower()
if ($actual -ne $sha256) {
    Remove-Item -Force $tarballPath
    throw "minirootfs 체크섬 불일치: 기대 $sha256, 실제 $actual"
}
Write-Step "minirootfs 체크섬 확인: $sha256"

try {
    # 2. 임시 빌드 배포판 등록
    Write-Step "임시 배포판 '$BuildDistro' 등록"
    if (Test-Path $BuildVhdDir) { Remove-Item -Recurse -Force $BuildVhdDir }
    New-Item -ItemType Directory -Force $BuildVhdDir | Out-Null
    & wsl.exe --import $BuildDistro $BuildVhdDir $tarballPath --version 2
    if ($LASTEXITCODE -ne 0) { throw "wsl --import 실패 (종료 코드 $LASTEXITCODE)" }

    # 3. 배포판 안에서 build-rootfs.sh 실행 (GNU tar만 추가 설치)
    $shPath = ConvertTo-WslPath $ShScript
    Write-Step "build-rootfs.sh 실행: $shPath"
    & wsl.exe -d $BuildDistro -u root -- sh -c "apk add --no-cache tar >/dev/null && sh '$shPath'"
    if ($LASTEXITCODE -ne 0) { throw "build-rootfs.sh 실패 (종료 코드 $LASTEXITCODE)" }
}
finally {
    if ($KeepBuildDistro) {
        Write-Step "임시 배포판 '$BuildDistro'을(를) 남겨 둡니다. (-KeepBuildDistro)"
    }
    elseif (Test-DistroExists $BuildDistro) {
        Write-Step "임시 배포판 '$BuildDistro' 삭제"
        & wsl.exe --unregister $BuildDistro | Out-Null
        Remove-Item -Recurse -Force $BuildVhdDir -ErrorAction SilentlyContinue
    }
}

$out = Join-Path $RepoDir 'dist\gorae-rootfs.tar'
$hash = (Get-FileHash -Algorithm SHA256 $out).Hash.ToLower()
Write-Step ("완료: {0} ({1:N1} MB, sha256 {2})" -f $out, ((Get-Item $out).Length / 1MB), $hash)
