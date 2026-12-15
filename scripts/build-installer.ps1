# Gorae 설치 파일(dist\installer\Gorae-Setup-<버전>.exe)을 만든다. 인터넷이 없는 PC에서도 설치·실행되도록 필요한 것을 모두 담는다.
#   gorae.exe + gorae-rootfs.tar + docker CLI(docker, buildx, compose) + (선택) WebView2 런타임 오프라인 설치기
#
# 순서: 릴리스 exe 빌드 → rootfs 확인 → CLI 내려받기(fetch-docker-cli.ps1) → WebView2 설치기 확인 → Inno Setup 컴파일
# 필요한 것: Node/Rust(exe 빌드), dist\gorae-rootfs.tar(scripts\build-rootfs.ps1), Inno Setup(scripts\install-innosetup.ps1)
#
# 사용: powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1 [-SkipBuild] [-NoWebView2]
#   -SkipBuild    이미 빌드한 src-tauri\target\release\gorae.exe 를 그대로 쓴다
#   -NoWebView2   WebView2 설치기를 담지 않는다(설치 파일이 약 300 MB 작아지지만, 런타임이 없는 PC에서는 따로 설치해야 한다)

param([switch]$SkipBuild, [switch]$NoWebView2)
$ErrorActionPreference = 'Stop'

# WebView2 Evergreen Standalone 설치기(x64). 주소는 Microsoft가 최신 파일로 계속 바꾸는 고정 링크라,
# 내려받은 파일이 아래 해시와 다르면 중단한다. 새 버전이면 서명(Microsoft Corporation)을 확인한 뒤 해시와 docs/THIRD_PARTY.md를 함께 갱신한다.
$WebView2 = @{
    Url    = 'https://go.microsoft.com/fwlink/p/?LinkId=2124701'
    File   = 'MicrosoftEdgeWebView2RuntimeInstallerX64.exe'
    Sha256 = '00e9d4b9a1fc262393234092f4aa5ec565479caed2801d2df01634a7429674eb'
    Signer = 'Microsoft Corporation'
}

$Repo = Split-Path -Parent $PSScriptRoot
$Cache = Join-Path $Repo 'dist\cache\installer'
$OutDir = Join-Path $Repo 'dist\installer'
New-Item -ItemType Directory -Force $Cache, $OutDir | Out-Null

$version = (Select-String -Path (Join-Path $Repo 'src-tauri\Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "버전: $version"

# 1) 릴리스 exe
$exe = Join-Path $Repo 'src-tauri\target\release\gorae.exe'
if (-not $SkipBuild) {
    if (-not (Test-Path (Join-Path $Repo 'ui\node_modules'))) { npm ci --prefix (Join-Path $Repo 'ui'); if ($LASTEXITCODE) { throw 'npm ci 실패' } }
    Push-Location $Repo
    try { node ui\node_modules\@tauri-apps\cli\tauri.js build --no-bundle; if ($LASTEXITCODE) { throw 'tauri build 실패' } } finally { Pop-Location }
}
if (-not (Test-Path $exe)) { throw "gorae.exe 가 없습니다: $exe" }

# 2) rootfs
$rootfs = Join-Path $Repo 'dist\gorae-rootfs.tar'
if (-not (Test-Path $rootfs)) { throw "gorae-rootfs.tar 가 없습니다. 먼저 scripts\build-rootfs.ps1 을 실행하세요: $rootfs" }

# 3) docker CLI
& (Join-Path $PSScriptRoot 'fetch-docker-cli.ps1')
$cli = Join-Path $Repo 'dist\cli'
if (-not (Test-Path (Join-Path $cli 'docker.exe'))) { throw 'dist\cli\docker.exe 가 없습니다' }

# 3-1) 라이선스 전문과 소스 제공 안내문
& (Join-Path $PSScriptRoot 'fetch-licenses.ps1')
$licenses = Join-Path $Repo 'dist\licenses'
if (-not (Test-Path (Join-Path $licenses 'SOURCE.txt'))) { throw 'dist\licenses\SOURCE.txt 가 없습니다' }

# 4) WebView2 설치기
$wv2 = $null
if (-not $NoWebView2) {
    $wv2 = Join-Path $Cache $WebView2.File
    if (-not (Test-Path $wv2) -or ((Get-FileHash $wv2 -Algorithm SHA256).Hash -ne $WebView2.Sha256.ToUpper())) {
        Write-Host "내려받는 중: $($WebView2.Url)"
        Invoke-WebRequest -Uri $WebView2.Url -OutFile $wv2 -UseBasicParsing
    }
    $actual = (Get-FileHash $wv2 -Algorithm SHA256).Hash
    if ($actual -ne $WebView2.Sha256.ToUpper()) {
        throw "WebView2 설치기의 해시가 고정값과 다릅니다(Microsoft가 새 버전을 올렸을 수 있습니다).`n  기대: $($WebView2.Sha256)`n  실제: $($actual.ToLower())`n  서명을 확인한 뒤 이 스크립트와 docs/THIRD_PARTY.md의 해시를 갱신하세요."
    }
    $sig = Get-AuthenticodeSignature $wv2
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch [regex]::Escape($WebView2.Signer)) {
        throw "WebView2 설치기의 서명을 확인할 수 없습니다: $($sig.Status) $($sig.SignerCertificate.Subject)"
    }
    Write-Host "확인됨(SHA-256, 서명: $($WebView2.Signer)): $($WebView2.File)"
}

# 5) Inno Setup
$iscc = @($env:ISCC, (Join-Path $Repo 'tools\innosetup\ISCC.exe'),
          "${env:ProgramFiles(x86)}\Inno Setup 7\ISCC.exe", "${env:ProgramFiles}\Inno Setup 7\ISCC.exe",
          "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup(ISCC.exe)을 찾을 수 없습니다. scripts\install-innosetup.ps1 을 실행하세요.' }

# 6) 컴파일
$defs = @(
    "/DAppVersion=$version",
    "/DSourceExe=$exe",
    "/DRootfsTar=$rootfs",
    "/DCliDir=$cli",
    "/DLicensesDir=$licenses",
    "/DThirdParty=$(Join-Path $Repo 'docs\THIRD_PARTY.md')",
    "/DIconFile=$(Join-Path $Repo 'src-tauri\icons\icon.ico')",
    "/DOutDir=$OutDir"
)
if ($wv2) { $defs += "/DWebView2Exe=$wv2" }
Write-Host "컴파일 중: $iscc"
& $iscc @defs (Join-Path $Repo 'installer\gorae.iss')
if ($LASTEXITCODE) { throw "ISCC 실패 (종료 코드 $LASTEXITCODE)" }

$setup = Join-Path $OutDir "Gorae-Setup-$version.exe"
$hash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$setup.sha256", "$hash *Gorae-Setup-$version.exe`n", (New-Object Text.UTF8Encoding($false)))
Write-Host ''
Write-Host ("완료: {0} ({1:N0} MB)" -f $setup, ((Get-Item $setup).Length / 1MB))
Write-Host "SHA-256: $hash"
