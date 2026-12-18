param(
    [string]$ExtensionId = "ahibigeaehglcmkelnhbafchppenbahp",
    [string]$FirefoxExtensionId = "extension@avatarana.org",
    [string]$HostExePath = "$PSScriptRoot\..\..\target\release\avatarana-native-host.exe"
)

$ErrorActionPreference = "Stop"
$resolvedExe = (Resolve-Path $HostExePath).Path
$manifestDir = Join-Path $env:LOCALAPPDATA "Avatarana\NativeMessaging"
New-Item -ItemType Directory -Force -Path $manifestDir | Out-Null

$escapedExe = $resolvedExe.Replace("\", "\\")
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

# 1. Chromium / Chrome / Edge / Opera GX Native Messaging manifest
$chromiumManifestPath = Join-Path $manifestDir "org.avatarana.host.json"
$template = Get-Content (Join-Path $PSScriptRoot "org.avatarana.host.json.template") -Raw
$chromiumContent = $template.Replace("__EXE_PATH__", $escapedExe).Replace("__EXTENSION_ID__", $ExtensionId)
[System.IO.File]::WriteAllText($chromiumManifestPath, $chromiumContent, $utf8NoBom)

# 2. Mozilla Firefox Native Messaging manifest
$firefoxManifestPath = Join-Path $manifestDir "org.avatarana.host.firefox.json"
$firefoxJson = @"
{
  "name": "org.avatarana.host",
  "description": "Avatarana Native Messaging Host (Mozilla Firefox)",
  "path": "$escapedExe",
  "type": "stdio",
  "allowed_extensions": [
    "$FirefoxExtensionId"
  ]
}
"@
[System.IO.File]::WriteAllText($firefoxManifestPath, $firefoxJson, $utf8NoBom)

$chromiumRegPaths = @(
    "HKCU:\Software\Google\Chrome\NativeMessagingHosts\org.avatarana.host",
    "HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\org.avatarana.host",
    "HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\org.avatarana.host",
    "HKCU:\Software\Chromium\NativeMessagingHosts\org.avatarana.host",
    "HKCU:\Software\Opera Software\NativeMessagingHosts\org.avatarana.host"
)

foreach ($reg in $chromiumRegPaths) {
    New-Item -Path $reg -Force | Out-Null
    Set-ItemProperty -Path $reg -Name "(Default)" -Value $chromiumManifestPath
}

$firefoxRegPath = "HKCU:\Software\Mozilla\NativeMessagingHosts\org.avatarana.host"
New-Item -Path $firefoxRegPath -Force | Out-Null
Set-ItemProperty -Path $firefoxRegPath -Name "(Default)" -Value $firefoxManifestPath

Write-Host "Registered Avatarana Native Messaging Host for Chrome, Brave, Edge, Firefox, and Opera GX at $manifestDir"
