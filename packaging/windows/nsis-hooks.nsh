!macro NSIS_HOOK_POSTINSTALL
  ; Register Avatarana Native Messaging host manifests for Chrome, Edge, Firefox, and Opera GX (HKCU, idempotent)
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\packaging\windows\register-native-host.ps1" -HostExePath "$INSTDIR\avatarana-native-host.exe"'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Remove ONLY Avatarana-owned Native Messaging and optional startup registrations; preserve user downloads
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\packaging\windows\unregister-native-host.ps1"'
!macroend
