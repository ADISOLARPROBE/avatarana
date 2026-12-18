param(
    [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$releaseDir = Join-Path $repoRoot "target\release"
$bundleDir = Join-Path $releaseDir "bundle\windows"
$stageDir = Join-Path $bundleDir "Avatarana-$Version-windows-x64"

if (Test-Path $stageDir) {
    Remove-Item -Path $stageDir -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

foreach ($bin in @("avatarana-desktop.exe", "avatarana-native-host.exe", "avatarana.exe")) {
    $full = Join-Path $releaseDir $bin
    if (-not (Test-Path $full)) {
        throw "Missing release binary: $full"
    }
    Copy-Item -Path $full -Destination (Join-Path $stageDir $bin) -Force
}

# Optional Authenticode signing when AVATARANA_SIGN_CERT_THUMBPRINT is configured
if ($env:AVATARANA_SIGN_CERT_THUMBPRINT) {
    $cert = Get-ChildItem "Cert:\CurrentUser\My\$($env:AVATARANA_SIGN_CERT_THUMBPRINT)" -ErrorAction SilentlyContinue
    if ($cert) {
        foreach ($exe in Get-ChildItem $stageDir -Filter "*.exe") {
            Set-AuthenticodeSignature -FilePath $exe.FullName -Certificate $cert -HashAlgorithm SHA256 | Out-Null
        }
    }
}

foreach ($doc in @("README.md", "LICENSE-MIT", "LICENSE-APACHE", "THIRD_PARTY_LICENSES.md")) {
    Copy-Item -Path (Join-Path $repoRoot $doc) -Destination (Join-Path $stageDir $doc) -Force
}

$extStage = Join-Path $stageDir "browser-extensions"
New-Item -ItemType Directory -Force -Path $extStage | Out-Null
foreach ($pkg in @("chromium", "brave", "firefox", "opera-gx")) {
    Copy-Item -Path (Join-Path $repoRoot "browser-extensions\$pkg") -Destination $extStage -Recurse -Force
}

$pkgStage = Join-Path $stageDir "packaging\windows"
New-Item -ItemType Directory -Force -Path $pkgStage | Out-Null
foreach ($f in @("org.avatarana.host.json.template", "register-native-host.ps1", "unregister-native-host.ps1", "install-avatarana.ps1", "nsis-hooks.nsh")) {
    Copy-Item -Path (Join-Path $PSScriptRoot $f) -Destination (Join-Path $pkgStage $f) -Force
}

$zipPath = Join-Path $bundleDir "Avatarana-$Version-windows-x64-installer.zip"
if (Test-Path $zipPath) {
    Remove-Item -Path $zipPath -Force
}
Compress-Archive -Path "$stageDir\*" -DestinationPath $zipPath -Force

$zipHash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
$sumsPath = Join-Path $bundleDir "SHA256SUMS.txt"
[System.IO.File]::WriteAllText(
    $sumsPath,
    "$zipHash  Avatarana-$Version-windows-x64-installer.zip`n",
    (New-Object System.Text.UTF8Encoding($false))
)

Write-Host "Packaged Windows installer bundle: $zipPath (SHA-256: $zipHash)"
