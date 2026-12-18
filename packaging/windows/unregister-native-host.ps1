param(
    [switch]$KeepStartupEntry
)

$regPaths = @(
    "HKCU:\Software\Google\Chrome\NativeMessagingHosts\org.avatarana.host",
    "HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\org.avatarana.host",
    "HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\org.avatarana.host",
    "HKCU:\Software\Chromium\NativeMessagingHosts\org.avatarana.host",
    "HKCU:\Software\Opera Software\NativeMessagingHosts\org.avatarana.host",
    "HKCU:\Software\Mozilla\NativeMessagingHosts\org.avatarana.host"
)

foreach ($reg in $regPaths) {
    if (Test-Path $reg) {
        Remove-Item -Path $reg -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if (-not $KeepStartupEntry) {
    Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "Avatarana" -ErrorAction SilentlyContinue
}

$manifestDir = Join-Path $env:LOCALAPPDATA "Avatarana\NativeMessaging"
foreach ($file in @("org.avatarana.host.json", "org.avatarana.host.firefox.json")) {
    $full = Join-Path $manifestDir $file
    if (Test-Path $full) {
        Remove-Item -Path $full -Force -ErrorAction SilentlyContinue
    }
}

Write-Host "Removed Avatarana-owned Native Messaging registrations cleanly (user downloads and browser profiles preserved)."
