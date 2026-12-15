# 설치기 빌드 도구(Inno Setup)를 저장소의 tools\innosetup 에 사용자 권한으로 설치한다. 관리자 권한 불필요.
# 버전과 SHA-256은 아래에 고정하고 docs/THIRD_PARTY.md 에도 적는다. 체크섬과 Authenticode 서명을 모두 확인한다.
#
# 사용: powershell -ExecutionPolicy Bypass -File scripts\install-innosetup.ps1

$ErrorActionPreference = 'Stop'

$Version = '7.1.1'
$Url     = 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe'
$Sha256  = '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0'
$Signer  = 'Pyrsys B.V.'    # 서명 인증서 주체(CN)

$Repo    = Split-Path -Parent $PSScriptRoot
$Cache   = Join-Path $Repo 'dist\cache\installer'
$Setup   = Join-Path $Cache "innosetup-$Version-x64.exe"
$Dest    = Join-Path $Repo 'tools\innosetup'
$Iscc    = Join-Path $Dest 'ISCC.exe'

if (Test-Path $Iscc) {
    Write-Host "이미 설치되어 있습니다: $Iscc"
    & $Iscc /? 2>&1 | Select-Object -First 1
    return
}

New-Item -ItemType Directory -Force $Cache | Out-Null
if (-not (Test-Path $Setup) -or ((Get-FileHash $Setup -Algorithm SHA256).Hash -ne $Sha256.ToUpper())) {
    Write-Host "내려받는 중: $Url"
    Invoke-WebRequest -Uri $Url -OutFile $Setup -UseBasicParsing
}
$actual = (Get-FileHash $Setup -Algorithm SHA256).Hash
if ($actual -ne $Sha256.ToUpper()) {
    Remove-Item $Setup -Force
    throw "체크섬이 다릅니다: $Setup`n  기대: $Sha256`n  실제: $($actual.ToLower())"
}
$sig = Get-AuthenticodeSignature $Setup
if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch [regex]::Escape($Signer)) {
    throw "서명을 확인할 수 없습니다: $($sig.Status) $($sig.SignerCertificate.Subject)"
}
Write-Host "확인됨(SHA-256, 서명: $Signer)"

New-Item -ItemType Directory -Force $Dest | Out-Null
$p = Start-Process -FilePath $Setup -Wait -PassThru -ArgumentList @(
    '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER', '/NOICONS', "/DIR=`"$Dest`""
)
if ($p.ExitCode -ne 0 -or -not (Test-Path $Iscc)) { throw "Inno Setup 설치 실패 (종료 코드 $($p.ExitCode))" }
Write-Host "설치됨: $Iscc"
