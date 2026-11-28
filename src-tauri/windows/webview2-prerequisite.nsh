; .onInit calls this gate in GUI, passive and silent runs before the
; maintenance page's existing-uninstaller step or any new app install writes.
!macro ASTER_WEBVIEW2_PREREQUISITE
  ; Don't inherit updater elevation: the package is currentUser only.
  ; Check the Evergreen application ID, not one of the Edge preview channels.
  ReadRegStr $R7 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${If} $R7 == ""
  ${OrIf} $R7 == "0.0.0.0"
    ReadRegStr $R7 HKCU "SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${EndIf}
  ${If} $R7 == ""
  ${OrIf} $R7 == "0.0.0.0"
    DetailPrint "ASTER-WEBVIEW2-MISSING: Microsoft WebView2 Evergreen x64 is not registered for this Windows user."
    MessageBox MB_OK|MB_ICONSTOP "Microsoft WebView2 Evergreen x64 is required. Install the official runtime for this Windows user and retry Aster Setup. Setup did not install or launch Aster." /SD IDOK
    SetErrorLevel 10
    Quit
  ${EndIf}

  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  ClearErrors
  File /oname=aster-webview2-preflight.exe "${MAINBINARYSRCPATH}"
  ${If} ${Errors}
    StrCpy $R8 11
  ${Else}
    ClearErrors
    ExecWait '"$PLUGINSDIR\aster-webview2-preflight.exe" --aster-webview2-preflight' $R8
    ${If} ${Errors}
      StrCpy $R8 11
    ${EndIf}
  ${EndIf}
  SetOutPath "$EXEDIR"
  ${If} $R8 != 0
    DetailPrint "ASTER-WEBVIEW2-UNUSABLE: prerequisite probe returned $R8."
    MessageBox MB_OK|MB_ICONSTOP "Microsoft WebView2 Evergreen x64 could not start for this Windows user (Aster prerequisite code $R8). Repair or install the official runtime and retry. Setup did not install or launch Aster." /SD IDOK
    SetErrorLevel 11
    Quit
  ${EndIf}
  DetailPrint "ASTER-WEBVIEW2-READY: the current user created an Evergreen WebView2 controller."
!macroend
