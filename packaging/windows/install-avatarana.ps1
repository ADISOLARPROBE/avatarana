param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\Avatarana"),
    [string]$SourceBinDir = "$PSScriptRoot\..\..\target\release",
    [string]$ExtensionId = "ahibigeaehglcmkelnhbafchppenbahp",
    [switch]$EnableLaunchAtLogin
)

$ErrorActionPreference = "Stop"

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

foreach ($bin in @("avatarana-desktop.exe", "avatarana-native-host.exe", "avatarana.exe")) {
    $src = Join-Path $SourceBinDir $bin
    if (-not (Test-Path $src)) {
        throw "Required release binary missing at $src. Build release targets first."
    }
    Copy-Item -Path $src -Destination (Join-Path $InstallDir $bin) -Force
}

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$extSrc = Join-Path $repoRoot "browser-extensions"
if (Test-Path $extSrc) {
    $extDst = Join-Path $InstallDir "browser-extensions"
    New-Item -ItemType Directory -Force -Path $extDst | Out-Null
    foreach ($pkg in @("chromium", "brave", "firefox", "opera-gx")) {
        $pSrc = Join-Path $extSrc $pkg
        if (Test-Path $pSrc) {
            Copy-Item -Path $pSrc -Destination $extDst -Recurse -Force
        }
    }
}

$winScriptsDst = Join-Path $InstallDir "packaging\windows"
New-Item -ItemType Directory -Force -Path $winScriptsDst | Out-Null
foreach ($scriptFile in @("org.avatarana.host.json.template", "register-native-host.ps1", "unregister-native-host.ps1")) {
    Copy-Item -Path (Join-Path $PSScriptRoot $scriptFile) -Destination (Join-Path $winScriptsDst $scriptFile) -Force
}

# Generate clean uninstaller script inside InstallDir
$uninstallScript = Join-Path $InstallDir "uninstall-avatarana.ps1"
$uninstallBody = @'
$ErrorActionPreference = "SilentlyContinue"
Stop-Process -Name "avatarana-desktop","avatarana-native-host","avatarana" -Force -ErrorAction SilentlyContinue
& "$PSScriptRoot\packaging\windows\unregister-native-host.ps1"
Remove-Item -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Avatarana" -Recurse -Force -ErrorAction SilentlyContinue
$startShortcut = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Avatarana.lnk"
if (Test-Path $startShortcut) { Remove-Item $startShortcut -Force }
Write-Host "Avatarana browser registrations and shortcuts removed. User downloads preserved."
'@
[System.IO.File]::WriteAllText($uninstallScript, $uninstallBody, (New-Object System.Text.UTF8Encoding($false)))

# Register Native Messaging for Chrome, Edge, Firefox, and Opera GX
& (Join-Path $winScriptsDst "register-native-host.ps1") -ExtensionId $ExtensionId -HostExePath (Join-Path $InstallDir "avatarana-native-host.exe")

# Optional Launch-at-Login (never enabled silently)
if ($EnableLaunchAtLogin) {
    $desktopExe = Join-Path $InstallDir "avatarana-desktop.exe"
    Set-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "Avatarana" -Value "`"$desktopExe`" --mini-only"
}

# Register Windows Installed Apps (HKCU Uninstall) entry
$uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Avatarana"
New-Item -Path $uninstallKey -Force | Out-Null
Set-ItemProperty -Path $uninstallKey -Name "DisplayName" -Value "Avatarana"
Set-ItemProperty -Path $uninstallKey -Name "DisplayVersion" -Value "0.1.0"
Set-ItemProperty -Path $uninstallKey -Name "Publisher" -Value "Avatarana Open Source Project"
Set-ItemProperty -Path $uninstallKey -Name "InstallLocation" -Value $InstallDir
Set-ItemProperty -Path $uninstallKey -Name "DisplayIcon" -Value (Join-Path $InstallDir "avatarana-desktop.exe")
Set-ItemProperty -Path $uninstallKey -Name "UninstallString" -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstallScript`""
Set-ItemProperty -Path $uninstallKey -Name "NoModify" -Type DWord -Value 1
Set-ItemProperty -Path $uninstallKey -Name "NoRepair" -Type DWord -Value 0

Write-Host "Avatarana installed to $InstallDir"
