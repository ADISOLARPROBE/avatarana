# Avatarana for Opera GX

Manifest V3 extension tailored for **Opera GX** (toolbar popup + native **Opera GX left sidebar panel**, automatic download interception, context-menu actions, and passive HLS/DASH/media stream detection).

## Fixed Extension ID

Because `manifest.json` includes a pinned RSA public key, Opera GX assigns the deterministic Extension ID:

`ahibigeaehglcmkelnhbafchppenbahp`

## Setup in 2 Steps

1. **Register the Native Messaging Host**
   - Either click **Register Opera GX & Chromium Host** inside `avatarana-desktop.exe` (**Integrations** tab), **or** run:
     ```powershell
     & "..\..\packaging\windows\register-native-host.ps1"
     ```
2. **Load in Opera GX**
   - Open `opera://extensions` in Opera GX.
   - Toggle **Developer mode** ON (top-right).
   - Click **Load unpacked** and select this `browser-extensions/opera-gx` folder.
   - Pin **Avatarana** to the toolbar or open it directly from the **Opera GX Left Sidebar**!
