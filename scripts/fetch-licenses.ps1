# 배포물에 들어가는 외부 구성 요소의 라이선스 전문을 내려받아 dist\licenses 에 모은다.
# 설치기(installer\gorae.iss)가 이 폴더를 {app}\licenses 로 설치한다. build-installer.ps1 이 자동으로 호출한다.
#
# - 프로젝트별 LICENSE/NOTICE는 배포하는 버전의 태그에서, 일반 라이선스 문서(GPL, LGPL, MPL 등)는 SPDX 라이선스 목록에서 받는다.
# - 해시는 처음 받을 때(2026-12-15) 기록해 고정했다. 값이 다르면 중단한다(원본이 바뀌었거나 변조).
# - busybox LICENSE 는 installer\licenses 에 넣어 둔 파일을 쓴다(소스 압축 파일 1.38.0에서 꺼낸 것).
# - SOURCE.txt 는 dist\gorae-rootfs.manifest.txt 의 실제 패키지 버전으로 만든다(없으면 중단).
#
# 사용: powershell -ExecutionPolicy Bypass -File scripts\fetch-licenses.ps1 [-Force]

param([switch]$Force)
$ErrorActionPreference = 'Stop'
$Repo  = Split-Path -Parent $PSScriptRoot
$Cache = Join-Path $Repo 'dist\cache\licenses'
$Out   = Join-Path $Repo 'dist\licenses'
New-Item -ItemType Directory -Force $Cache, $Out | Out-Null

$Items = @(
    @{ Name = 'moby-LICENSE'; Url = 'https://raw.githubusercontent.com/moby/moby/docker-v29.10.2/LICENSE'; Sha256 = '7c87873291f289713ac5df48b1f2010eb6963752bbd6b530416ab99fc37914a8' }
    @{ Name = 'moby-NOTICE'; Url = 'https://raw.githubusercontent.com/moby/moby/docker-v29.10.2/NOTICE'; Sha256 = 'a249c4197359eee43031d16cecb172326f92ee7b6701af99dfe5c3e5b3d5eca9' }
    @{ Name = 'docker-cli-LICENSE'; Url = 'https://raw.githubusercontent.com/docker/cli/v29.10.2/LICENSE'; Sha256 = '2d81ea060825006fc8f3fe28aa5dc0ffeb80faf325b612c955229157b8c10dc0' }
    @{ Name = 'docker-cli-NOTICE'; Url = 'https://raw.githubusercontent.com/docker/cli/v29.10.2/NOTICE'; Sha256 = 'a8c869fbda819afb8d80e0ac19bac52e766bc6c19cb38cf94f52d64c4be2aab6' }
    @{ Name = 'buildx-LICENSE'; Url = 'https://raw.githubusercontent.com/docker/buildx/v0.39.1/LICENSE'; Sha256 = 'cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30' }
    @{ Name = 'compose-LICENSE'; Url = 'https://raw.githubusercontent.com/docker/compose/v5.8.1/LICENSE'; Sha256 = '58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd' }
    @{ Name = 'compose-NOTICE'; Url = 'https://raw.githubusercontent.com/docker/compose/v5.8.1/NOTICE'; Sha256 = 'b7dca0a6b01fa7365e4892877a6321179ee343d72ee87a96cfc222141b99a1e6' }
    @{ Name = 'containerd-LICENSE'; Url = 'https://raw.githubusercontent.com/containerd/containerd/v2.4.3/LICENSE'; Sha256 = '4bbe3b885e8cd1907ab4cf9a41e862e74e24b5422297a4f2fe524e6a30ada2b4' }
    @{ Name = 'containerd-NOTICE'; Url = 'https://raw.githubusercontent.com/containerd/containerd/v2.4.3/NOTICE'; Sha256 = '03f0b4bcaecfdb491ef5a7d320e2c2adf886c732d34e3fff87d52dbaec64d8c3' }
    @{ Name = 'runc-LICENSE'; Url = 'https://raw.githubusercontent.com/opencontainers/runc/v1.6.0/LICENSE'; Sha256 = '552a739c3b25792263f731542238b92f6f8d07e9a488eae27e6c4690038a8243' }
    @{ Name = 'runc-NOTICE'; Url = 'https://raw.githubusercontent.com/opencontainers/runc/v1.6.0/NOTICE'; Sha256 = 'e94a9789f41c5c3d6f74212571e6f44367de88269f1ce9c32f26c1b67eec6e7f' }
    @{ Name = 'tini-LICENSE'; Url = 'https://raw.githubusercontent.com/krallin/tini/v0.19.0/LICENSE'; Sha256 = 'e5f46bca81266bdd511cf08018d66866870531794569c04f9b45f50dd23c28b0' }
    @{ Name = 'musl-COPYRIGHT'; Url = 'https://raw.githubusercontent.com/kraj/musl/v1.2.6/COPYRIGHT'; Sha256 = 'b870108ec5e7790e9f9919064f1b9421d62d5f9b0e6c230c6adf7ea2da62e97b' }
    @{ Name = 'SPDX-Apache-2.0.txt'; Url = 'https://raw.githubusercontent.com/spdx/license-list-data/main/text/Apache-2.0.txt'; Sha256 = '074e6e32c86a4c0ef8b3ed25b721ca23aca83df277cd88106ef7177c354615ff' }
    @{ Name = 'SPDX-BSD-2-Clause.txt'; Url = 'https://raw.githubusercontent.com/spdx/license-list-data/main/text/BSD-2-Clause.txt'; Sha256 = 'f32fb3b417a194167cfad068223fc975ba96c5960513a10f66a3c28720aec1df' }
    @{ Name = 'SPDX-GCC-exception-3.1.txt'; Url = 'https://raw.githubusercontent.com/spdx/license-list-data/main/text/GCC-exception-3.1.txt'; Sha256 = '7103d4f7f7e2f8ce10d282a05e0689637f8d6d9ef7b399d808d1da313e69b960' }
    @{ Name = 'SPDX-GPL-2.0-only.txt'; Url = 'https://raw.githubusercontent.com/spdx/license-list-data/main/text/GPL-2.0-only.txt'; Sha256 = 'aaf135472f81c5b4a0dca9367e5bb5e9750032b5bebe5442b36e4c0a47430df3' }
    @{ Name = 'SPDX-LGPL-2.1-only.txt'; Url = 'https://raw.githubusercontent.com/spdx/license-list-data/main/text/LGPL-2.1-only.txt'; Sha256 = '5749785c8bdefafcb5d798270ed0a967036fe2ca63dcedade1627565dfef81d2' }
    @{ Name = 'SPDX-LGPL-3.0-only.txt'; Url = 'https://raw.githubusercontent.com/spdx/license-list-data/main/text/LGPL-3.0-only.txt'; Sha256 = '996af0513df21f7496288951c41428a03c174e9e4a9d63665c57d670f845ccb1' }
    @{ Name = 'SPDX-MIT.txt'; Url = 'https://raw.githubusercontent.com/spdx/license-list-data/main/text/MIT.txt'; Sha256 = 'b05785f9f18e6716bab63424b11454513b9943a222595b70411009202fc592b5' }
    @{ Name = 'SPDX-MPL-2.0.txt'; Url = 'https://raw.githubusercontent.com/spdx/license-list-data/main/text/MPL-2.0.txt'; Sha256 = '66a3107d5ad6a058aab753eaac2047ccb2ed0e39465dd0fe5844da3e300d5172' }
    @{ Name = 'SPDX-Zlib.txt'; Url = 'https://raw.githubusercontent.com/spdx/license-list-data/main/text/Zlib.txt'; Sha256 = 'bfb1112d49db5b1daecdfef24bd7e2f3ea0bafb33aa67aa0ab51e2bf8407c03d' }
)

function Get-Pinned($item, $file) {
    $path = Join-Path $Cache $file
    if ((Test-Path $path) -and -not $Force) {
        if ((Get-FileHash $path -Algorithm SHA256).Hash.ToLower() -eq $item.Sha256) { return $path }
        Remove-Item $path -Force
    }
    Invoke-WebRequest -Uri $item.Url -OutFile $path -UseBasicParsing
    $actual = (Get-FileHash $path -Algorithm SHA256).Hash.ToLower()
    if ($actual -ne $item.Sha256) {
        Remove-Item $path -Force
        throw "해시가 고정값과 다릅니다: $($item.Url)`n  기대: $($item.Sha256)`n  실제: $actual"
    }
    return $path
}

# 이 폴더는 항상 생성물이므로 이전 결과를 지우고 다시 만든다
Get-ChildItem $Out -File -ErrorAction SilentlyContinue | Remove-Item -Force

foreach ($i in $Items) {
    $f = Get-Pinned $i $i.Name
    Copy-Item $f (Join-Path $Out $i.Name) -Force
}

# busybox 는 소스 압축 파일(https://busybox.net/downloads/busybox-1.38.0.tar.bz2, SHA-256 34f9ea6f...53bb2)의 LICENSE 를
# 저장소에 넣어 두었다(PC마다 tar/bzip2 동작이 달라 빌드 중 압축을 풀지 않는다). 해시를 확인하고 복사한다.
$bb = Join-Path $Repo 'installer\licenses\busybox-LICENSE'
if ((Get-FileHash $bb -Algorithm SHA256).Hash.ToLower() -ne 'bbfc9843646d483c334664f651c208b9839626891d8f17604db2146962f43548') { throw "installer\licenses\busybox-LICENSE 가 고정 해시와 다릅니다" }
Copy-Item $bb (Join-Path $Out 'busybox-LICENSE') -Force

# SOURCE.txt: 실제 설치된 패키지 버전으로 소스 제공 안내문을 만든다
$manifest = Join-Path $Repo 'dist\gorae-rootfs.manifest.txt'
if (-not (Test-Path $manifest)) { throw "gorae-rootfs.manifest.txt 가 없습니다. 먼저 scripts\build-rootfs.ps1 을 실행하세요: $manifest" }
$pk = Get-Content $manifest -Encoding UTF8 | Where-Object { $_ -match '^[a-z0-9_.+-]+-\d' }
$list = ($pk | ForEach-Object { "  - $_" }) -join "`r`n"
$text = @"
Gorae 에 포함된 오픈소스 소프트웨어의 소스 제공 안내 / Source code availability
================================================================================

Gorae 설치 파일의 gorae-rootfs.tar(WSL 배포판 "gorae")는 Alpine Linux 3.25 의 패키지로 만들어졌습니다.
이 배포판에는 GNU GPL / LGPL 등으로 배포되는 소프트웨어(busybox, apk-tools, iptables, libnftnl, libmnl,
libseccomp, libgcc 등)가 들어 있습니다. 해당 소프트웨어의 소스 코드는 아래에서 받을 수 있습니다.

1. Alpine 패키지 소스(빌드 레시피 APKBUILD + 패치)
   https://gitlab.alpinelinux.org/alpine/aports  (브랜치 3.25-stable, 디렉터리 main/<패키지>, community/<패키지>)
   각 패키지의 업스트림 소스 압축 파일은 APKBUILD 의 source= 항목에 적힌 주소에 있습니다.
2. 업스트림 프로젝트
   busybox  https://busybox.net/downloads/   (이 배포물은 1.38.0)
   iptables / libnftnl / libmnl  https://www.netfilter.org/
   libseccomp  https://github.com/seccomp/libseccomp
   musl  https://musl.libc.org/
3. 요청: 위 위치에서 받을 수 없거나 확인이 필요하면 이 프로그램을 배포한 담당자에게 요청하세요.

배포판에 설치된 패키지 (빌드 때 기록한 실제 버전, dist\gorae-rootfs.manifest.txt):
$list

라이선스 전문은 이 폴더의 파일을 보세요.
  *-LICENSE, *-NOTICE, musl-COPYRIGHT : 각 프로젝트가 배포하는 해당 버전의 라이선스 파일
  SPDX-*.txt : 일반 라이선스 문서(Apache-2.0, GPL-2.0, LGPL-2.1, LGPL-3.0, MPL-2.0, MIT, Zlib, BSD-2-Clause, GCC 런타임 예외)
  패키지와 라이선스의 대응은 설치 폴더의 THIRD_PARTY.md 표를 보세요.

Windows 쪽 docker CLI, buildx, compose 는 Apache-2.0 이며 소스는 https://github.com/docker/cli ,
/docker/buildx , /docker/compose 의 해당 태그에 있습니다.
"@
[IO.File]::WriteAllText((Join-Path $Out 'SOURCE.txt'), $text, (New-Object Text.UTF8Encoding($true)))

$n = (Get-ChildItem $Out -File).Count
Write-Host "라이선스 파일 $n 개: $Out"
