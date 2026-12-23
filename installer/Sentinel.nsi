Unicode true
ManifestSupportedOS all
RequestExecutionLevel admin
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "FileFunc.nsh"

Var InAppUpdate
Var WasInstalled
Var Installed

!define NAME "Sentinel Maintenance"
!define APPKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SentinelMaintenance"
Name "${NAME}"
OutFile "${DIST}\Sentinel-Setup-${VERSION}-x64.exe"
InstallDir "$PROGRAMFILES64\Sentinel Maintenance"
BrandingText "Sentinel   ·   ${VERSION}"
VIProductVersion "${NUMERIC_VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "Installation de Sentinel pour Windows x64"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Sentinel Maintenance"
!define MUI_ICON "${APPICON}"
!define MUI_UNICON "${APPICON}"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Bienvenue dans Sentinel"
!define MUI_WELCOMEPAGE_TEXT "Cet assistant installe Sentinel pour tous les utilisateurs du PC.$\r$\n$\r$\nAucune maintenance ne sera lancée pendant l’installation.$\r$\n$\r$\nFermez toute autre instance de Sentinel avant de continuer."
!define MUI_FINISHPAGE_TEXT "L’installation est terminée. Vous pouvez ouvrir Sentinel depuis le menu Démarrer ou le Bureau."
!define MUI_UNCONFIRMPAGE_TEXT_TOP "Retirer Sentinel de ce PC ? Les rapports et sauvegardes personnels seront conservés. Si vous souhaitez annuler les réglages, utilisez Profils > Restaurer dans Sentinel avant de le désinstaller."
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipForUpdate
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipForUpdate
!define MUI_PAGE_CUSTOMFUNCTION_SHOW FinishChoices
!define MUI_FINISHPAGE_BUTTON "&Terminer"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Ouvrir Sentinel"
!define MUI_FINISHPAGE_RUN_NOTCHECKED
!define MUI_FINISHPAGE_RUN_FUNCTION Relaunch
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "French"

!macro RequireClosed
  System::Call 'kernel32::OpenMutexW(i 0x00100000, i 0, w "Local\SentinelMaintenance5-Desktop") p .r0'
  ${If} $0 != 0
    System::Call 'kernel32::CloseHandle(p r0)'
    MessageBox MB_ICONSTOP "Fermez Sentinel avant de continuer." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend

Function SkipForUpdate
  ${If} $InAppUpdate == 1
    Abort
  ${EndIf}
FunctionEnd

Function FinishChoices
  ; 5.4 launches this Setup without arguments. Keep the choice visible.
  ${If} $WasInstalled == 1
    ${NSD_SetText} $mui.FinishPage.Run "Relancer Sentinel"
    ${NSD_Check} $mui.FinishPage.Run
  ${EndIf}
FunctionEnd

Function Relaunch
  IfSilent done
  StrCmp $Installed 1 0 done
  ClearErrors
  ExecWait '"$INSTDIR\Sentinel.exe" --relaunch-after-setup' $1
  IfErrors failed
  StrCmp $1 0 done
  failed:
    MessageBox MB_ICONINFORMATION "Mise à jour installée. Ouvrez Sentinel depuis le menu Démarrer pour continuer."
  done:
FunctionEnd

Function .onInstSuccess
  ${If} $InAppUpdate == 1
    Call Relaunch
  ${EndIf}
FunctionEnd

Function .onInit
  ${IfNot} ${AtLeastWin10}
  ${OrIfNot} ${IsNativeAMD64}
    MessageBox MB_ICONSTOP "Sentinel nécessite Windows 10 ou 11 sur un PC x64." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  SetRegView 64
  SetShellVarContext all
  ; Always use Program Files, even if a command-line directory was supplied.
  StrCpy $INSTDIR "$PROGRAMFILES64\Sentinel Maintenance"
  ${If} ${FileExists} "$INSTDIR\Sentinel.exe"
    StrCpy $WasInstalled 1
  ${EndIf}
  ${GetParameters} $0
  ${If} $0 S== "/SENTINELUPDATE"
  ${AndIfNot} ${Silent}
    StrCpy $InAppUpdate 1
    SetAutoClose true
  ${EndIf}
FunctionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all
  StrCpy $INSTDIR "$PROGRAMFILES64\Sentinel Maintenance"
FunctionEnd

Section "Sentinel"
  ${If} $InAppUpdate == 1
    ; Allow the GUI and its authenticated worker to finish closing.
    StrCpy $2 150
    closing:
      System::Call 'kernel32::OpenMutexW(i 0x00100000, i 0, w "Local\SentinelMaintenance5-Desktop") p .r0'
      StrCmp $0 0 closed
      System::Call 'kernel32::CloseHandle(p r0)'
      Sleep 100
      IntOp $2 $2 - 1
      IntCmp $2 0 closed closed closing
    closed:
  ${EndIf}
  !insertmacro RequireClosed
  ClearErrors
  SetOutPath "$INSTDIR"
  IfErrors failed
  SetOverwrite on
  File "/oname=Sentinel.exe" "${BINARY}"
  File "/oname=Licences.txt" "${DIST}\Licences.txt"
  WriteUninstaller "$INSTDIR\Desinstaller.exe"
  IfErrors failed
  CreateShortcut "$SMPROGRAMS\Sentinel Maintenance.lnk" "$INSTDIR\Sentinel.exe"
  CreateShortcut "$DESKTOP\Sentinel Maintenance.lnk" "$INSTDIR\Sentinel.exe"
  WriteRegStr HKLM "${APPKEY}" "DisplayName" "${NAME}"
  WriteRegStr HKLM "${APPKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${APPKEY}" "DisplayIcon" "$INSTDIR\Sentinel.exe"
  WriteRegStr HKLM "${APPKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${APPKEY}" "UninstallString" '"$INSTDIR\Desinstaller.exe"'
  WriteRegDWORD HKLM "${APPKEY}" "NoModify" 1
  WriteRegDWORD HKLM "${APPKEY}" "NoRepair" 1
  IfErrors failed
  StrCpy $Installed 1
  Goto done
  failed:
    MessageBox MB_ICONSTOP "Installation incomplète. Fermez Sentinel et relancez cet assistant." /SD IDOK
    SetErrorLevel 1
    Abort
  done:
SectionEnd

Section "Uninstall"
  !insertmacro RequireClosed
  ClearErrors
  Delete "$INSTDIR\Sentinel.exe"
  IfErrors 0 +4
    MessageBox MB_ICONSTOP "Fermez Sentinel avant de le désinstaller." /SD IDOK
    SetErrorLevel 1
    Abort
  Delete "$INSTDIR\Licences.txt"
  Delete "$SMPROGRAMS\Sentinel Maintenance.lnk"
  Delete "$DESKTOP\Sentinel Maintenance.lnk"
  DeleteRegKey HKLM "${APPKEY}"
  Delete "$INSTDIR\Desinstaller.exe"
  RMDir "$INSTDIR"
SectionEnd
