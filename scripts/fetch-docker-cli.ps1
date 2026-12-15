# Windows용 docker CLI, buildx, compose를 내려받아 dist\cli 에 배치한다.
#
# 결과 (src-tauri/src/config.rs 의 paths::cli_dir()가 기대하는 구조, 설치기가 bin\ 으로 복사한다)
#   dist\cli\docker.exe
#   dist\cli\cli-plugins\docker-buildx.exe
#   dist\cli\cli-plugins\docker-compose.exe
#
# 버전과 SHA-256은 아래에 고정하고 docs/THIRD_PARTY.md 에도 적는다. 값을 바꿀 때는 둘을 함께 고친다.
# 다운로드 파일은 dist\cache\cli 에 보관하고(체크섬이 맞으면 다시 받지 않는다), 체크섬이 다르면 중단한다.
#
# 사용: powershell -ExecutionPolicy Bypass -File scripts\fetch-docker-cli.ps1 [-Force]

param([switch]$Force)
$ErrorActionPreference = 'Stop'

# --- 고정 값 -----------------------------------------------------------------
# docker CLI: 엔진(rootfs의 docker-engine 29.10.2)과 같은 버전을 쓴다.
# 체크섬은 Docker가 공식으로 게시하지 않아서, 공식 URL에서 받은 파일의 해시를 처음 받을 때 기록해 고정했다(2026-12-15).
$Docker = @{
    Url    = 'https://download.docker.com/win/static/stable/x86_64/docker-29.10.2.zip'
    File   = 'docker-29.10.2.zip'
    Sha256 = '3438bfa948dbdc580c02d2f8679589a3ff18876192ee5ec999275b27a67b54bf'
}
# buildx v0.39.1: 릴리스의 checksums.txt에 Windows 실행 파일이 없어서 위와 같은 방식으로 고정했다.
$Buildx = @{
    Url    = 'https://github.com/docker/buildx/releases/download/v0.39.1/buildx-v0.39.1.windows-amd64.exe'
    File   = 'buildx-v0.39.1.windows-amd64.exe'
    Sha256 = '4a665d2c71f6f87a42313cb8847b8e834e2dfb1626a1b57fcdbaacf41a6c8387'
}
# compose v5.8.1: 릴리스의 .sha256 파일과 같은 값이다.
$Compose = @{
    Url    = 'https://github.com/docker/compose/releases/download/v5.8.1/docker-compose-windows-x86_64.exe'
    File   = 'docker-compose-windows-x86_64.exe'
    Sha256 = '7a0e8c884521adfb5dbf7c6250f89172cd7f5cb68ce284c401cc3fe1a116f988'
}
# ----------------------------------------------------------------------------

$Repo  = Split-Path -Parent $PSScriptRoot
$Cache = Join-Path $Repo 'dist\cache\cli'
$Out   = Join-Path $Repo 'dist\cli'
New-Item -ItemType Directory -Force $Cache, (Join-Path $Out 'cli-plugins') | Out-Null

function Get-Verified($item) {
    $path = Join-Path $Cache $item.File
    if ($Force -or -not (Test-Path $path) -or ((Get-FileHash $path -Algorithm SHA256).Hash -ne $item.Sha256.ToUpper())) {
        Write-Host "내려받는 중: $($item.Url)"
        Invoke-WebRequest -Uri $item.Url -OutFile $path -UseBasicParsing
    }
    $actual = (Get-FileHash $path -Algorithm SHA256).Hash
    if ($actual -ne $item.Sha256.ToUpper()) {
        Remove-Item $path -Force
        throw "체크섬이 다릅니다: $($item.File)`n  기대: $($item.Sha256)`n  실제: $($actual.ToLower())"
    }
    Write-Host "확인됨(SHA-256): $($item.File)"
    return $path
}

# docker.exe만 zip에서 꺼낸다(dockerd.exe, containerd-shim은 Windows 컨테이너용이라 쓰지 않는다).
$zip = Get-Verified $Docker
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    $entry = $archive.Entries | Where-Object { $_.FullName -eq 'docker/docker.exe' }
    if (-not $entry) { throw 'zip 안에 docker/docker.exe가 없습니다' }
    [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $Out 'docker.exe'), $true)
} finally { $archive.Dispose() }

Copy-Item (Get-Verified $Buildx)  (Join-Path $Out 'cli-plugins\docker-buildx.exe')   -Force
Copy-Item (Get-Verified $Compose) (Join-Path $Out 'cli-plugins\docker-compose.exe') -Force

Write-Host ''
Write-Host "완료: $Out"
& (Join-Path $Out 'docker.exe') --version
& (Join-Path $Out 'cli-plugins\docker-buildx.exe') docker-cli-plugin-metadata
& (Join-Path $Out 'cli-plugins\docker-compose.exe') docker-cli-plugin-metadata
