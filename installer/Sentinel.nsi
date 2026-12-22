Unicode true
ManifestSupportedOS all
RequestExecutionLevel admin
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"

!define NAME "Sentinel Maintenance"
!define APPKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SentinelMaintenance"
Name "${NAME}"
OutFile "${DIST}\Sentinel-Setup-${VERSION}-x64.exe"
InstallDir "$PROGRAMFILES64\Sentinel Maintenance"
BrandingText "Sentinel   ·   ${VERSION}"
VIProductVersion "${VERSION}.0"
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
!define MUI_FINISHPAGE_TEXT "Ouvrez Sentinel depuis le menu Démarrer ou le Bureau. Commencez par un bilan local pour découvrir votre configuration."
!define MUI_UNCONFIRMPAGE_TEXT_TOP "Retirer Sentinel de ce PC ? Les rapports et sauvegardes personnels seront conservés. Si vous souhaitez annuler les réglages, utilisez Profils > Restaurer dans Sentinel avant de le désinstaller."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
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
FunctionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all
  StrCpy $INSTDIR "$PROGRAMFILES64\Sentinel Maintenance"
FunctionEnd

Section "Sentinel"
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
