; Spotlight installer (NSIS 3). Per-user, no administrator needed.
;
; Sentinel Hub installs and updates the app by running the setup with `/S /D=<folder>` and removes it with
; `"Uninstall Spotlight.exe" /S _?=<folder>`, so those three things must keep working (see sentinel-hub/electron/main.js).
;
;   makensis /DVERSION=2.0.0 /DSOURCE_EXE=..\target\release\spotlight.exe installer\spotlight.nsi

Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !define VERSION "2.0.0"
!endif
!ifndef SOURCE_EXE
  !define SOURCE_EXE "..\target\release\spotlight.exe"
!endif

Name "Spotlight"
OutFile "Output\Spotlight-${VERSION}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Spotlight"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "Spotlight ${VERSION}"

!define MUI_ICON "..\crates\app\assets\spotlight.ico"
!define MUI_UNICON "..\crates\app\assets\spotlight.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\spotlight.exe"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Turkish"

; Closes the copy that runs from the install folder (not another spotlight.exe, e.g. a development build).
!macro StopRunning
  nsExec::Exec '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -Command "Get-Process spotlight -ErrorAction SilentlyContinue | Where-Object { $$_.Path -eq ''$INSTDIR\spotlight.exe'' } | Stop-Process -Force"'
  Pop $0
  Sleep 300
!macroend

Section "Spotlight" SecMain
  SetOutPath "$INSTDIR"
  !insertmacro StopRunning
  File "${SOURCE_EXE}"
  WriteUninstaller "$INSTDIR\Uninstall Spotlight.exe"

  CreateShortcut "$SMPROGRAMS\Spotlight.lnk" "$INSTDIR\spotlight.exe"

  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Spotlight" "DisplayName" "Spotlight"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Spotlight" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Spotlight" "Publisher" "Seku Software"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Spotlight" "DisplayIcon" "$INSTDIR\spotlight.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Spotlight" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Spotlight" "UninstallString" '"$INSTDIR\Uninstall Spotlight.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Spotlight" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Spotlight" "NoRepair" 1
SectionEnd

Section "Uninstall"
  !insertmacro StopRunning
  Delete "$INSTDIR\spotlight.exe"
  Delete "$SMPROGRAMS\Spotlight.lnk"
  Delete "$DESKTOP\Spotlight.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Spotlight"
  ; the "launch at startup" value, only when it points at this install (settings and the index in %APPDATA%\Spotlight stay)
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Spotlight"
  StrCmp $0 '"$INSTDIR\spotlight.exe"' 0 +2
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Spotlight"
  Delete "$INSTDIR\Uninstall Spotlight.exe"
  RMDir "$INSTDIR"
SectionEnd
