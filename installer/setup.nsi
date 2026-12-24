Unicode true
!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!define NAME "VTOL Launcher"
!define VERSION "0.1.0"
!define EXE "VTOL Launcher.exe"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\VTOL Launcher"

Name "${NAME}"
OutFile "..\dist\VTOL-Launcher-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\VTOL Launcher"
InstallDirRegKey HKCU "${UNINSTKEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

Var Replace
Var RadioSeparate
Var RadioReplace

!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Start VTOL Launcher"

!insertmacro MUI_PAGE_WELCOME
Page custom ModePage ModePageLeave
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  StrCpy $Replace 0
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/REPLACE" $1
  ${IfNot} ${Errors}
    StrCpy $Replace 1
  ${EndIf}
FunctionEnd

Function ModePage
  !insertmacro MUI_HEADER_TEXT "How should it run?" "You can change this later in Settings."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateRadioButton} 0 4u 100% 12u "Install separately (Steam stays as it is)"
  Pop $RadioSeparate
  ${NSD_CreateLabel} 14u 18u 94% 26u "Start it from the Start menu or desktop. Pressing Play in Steam still opens the original Mod Manager."
  Pop $0
  ${NSD_CreateRadioButton} 0 52u 100% 12u "Replace the Steam version"
  Pop $RadioReplace
  ${NSD_CreateLabel} 14u 66u 94% 36u "Pressing Play on VTOL VR Mod Loader in Steam opens this launcher. The original is kept and comes back if you uninstall. After a Steam update, switch it on again in Settings."
  Pop $0
  ${If} $Replace == 1
    ${NSD_Check} $RadioReplace
  ${Else}
    ${NSD_Check} $RadioSeparate
  ${EndIf}
  nsDialogs::Show
FunctionEnd

Function ModePageLeave
  ${NSD_GetState} $RadioReplace $Replace
FunctionEnd

Section "Install"
  SetOutPath "$INSTDIR"
  File "/oname=${EXE}" "..\src-tauri\target\release\vtol-launcher.exe"
  File "/oname=LICENSE.txt" "..\LICENSE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}"
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ${If} $Replace == 1
    ExecWait '"$INSTDIR\${EXE}" --replace-steam' $0
    ${If} $0 != 0
      MessageBox MB_ICONEXCLAMATION "The Steam version was not replaced. Close the Mod Manager, then switch it on in Settings." /SD IDOK
    ${EndIf}
  ${EndIf}
SectionEnd

Section "Uninstall"
  ExecWait '"$INSTDIR\${EXE}" --restore-steam' $0
  ${If} $0 != 0
    MessageBox MB_ICONEXCLAMATION "Steam's original Mod Manager could not be put back. In Steam, verify the files of VTOL VR Mod Loader." /SD IDOK
  ${EndIf}
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  DeleteRegKey HKCU "${UNINSTKEY}"
SectionEnd
