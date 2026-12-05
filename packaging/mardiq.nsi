Unicode true
!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!include "MUI2.nsh"
Name "Mardiq"
OutFile "..\dist\Mardiq-setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\Mardiq"
RequestExecutionLevel user
Icon "..\assets\mardiq.ico"
UninstallIcon "..\assets\mardiq.ico"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "$(ChooseDefaults)"
!define MUI_FINISHPAGE_RUN_FUNCTION OpenDefaults
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ShowFinish
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Estonian"
LangString ChooseDefaults ${LANG_ENGLISH} "Choose Mardiq for Markdown in Windows Default apps"
LangString ChooseDefaults ${LANG_ESTONIAN} "Vali Mardiq Windowsis Markdown-failide vaikerakenduseks"
Function IsMardiqDefault
  Exch $0
  Push $1
  Push $2
  StrCpy $2 ${NSIS_MAX_STRLEN}
  ; ASSOCSTR_EXECUTABLE for the effective default verb, including the user's choice.
  System::Call 'shlwapi::AssocQueryStringW(i 0, i 2, w r0, p 0, w .r1, *i r2) i.r0'
  ${If} $0 == 0
  ${AndIf} $1 == "$INSTDIR\mardiq.exe"
    StrCpy $0 1
  ${Else}
    StrCpy $0 0
  ${EndIf}
  Pop $2
  Pop $1
  Exch $0
FunctionEnd
Function ShowFinish
  Push $0
  Push ".md"
  Call IsMardiqDefault
  Pop $0
  ${If} $0 == 1
    Push ".markdown"
    Call IsMardiqDefault
    Pop $0
    ${If} $0 == 1
      ${NSD_Uncheck} $mui.FinishPage.Run
      ShowWindow $mui.FinishPage.Run ${SW_HIDE}
      GetDlgItem $0 $HWNDPARENT 1
      ${NSD_SetFocus} $0
    ${EndIf}
  ${EndIf}
  Pop $0
FunctionEnd
Function OpenDefaults
  ExecShell "open" "ms-settings:defaultapps?registeredAppUser=Mardiq"
FunctionEnd
Section
  SetRegView 64
  SetOutPath "$INSTDIR"
  File "..\dist\mardiq.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Mardiq.lnk" "$INSTDIR\mardiq.exe"
  WriteRegStr HKCU "Software\Classes\Applications\mardiq.exe" "FriendlyAppName" "Mardiq"
  WriteRegStr HKCU "Software\Classes\Applications\mardiq.exe\shell\open\command" "" '"$INSTDIR\mardiq.exe" -- "%1"'
  WriteRegStr HKCU "Software\Classes\Applications\mardiq.exe\SupportedTypes" ".md" ""
  WriteRegStr HKCU "Software\Classes\Applications\mardiq.exe\SupportedTypes" ".markdown" ""
  WriteRegStr HKCU "Software\Classes\Mardiq.Markdown\shell\open\command" "" '"$INSTDIR\mardiq.exe" -- "%1"'
  WriteRegStr HKCU "Software\Mardiq\Capabilities" "ApplicationName" "Mardiq"
  WriteRegStr HKCU "Software\Mardiq\Capabilities" "ApplicationDescription" "Markdown reader and editor"
  WriteRegStr HKCU "Software\Mardiq\Capabilities" "ApplicationIcon" '"$INSTDIR\mardiq.exe",0'
  WriteRegStr HKCU "Software\Mardiq\Capabilities\FileAssociations" ".md" "Mardiq.Markdown"
  WriteRegStr HKCU "Software\Mardiq\Capabilities\FileAssociations" ".markdown" "Mardiq.Markdown"
  WriteRegStr HKCU "Software\RegisteredApplications" "Mardiq" "Software\Mardiq\Capabilities"
  WriteRegStr HKCU "Software\Classes\Mardiq.Markdown\DefaultIcon" "" '"$INSTDIR\mardiq.exe",0'
  WriteRegStr HKCU "Software\Classes\Mardiq.Markdown" "" "Markdown (Mardiq)"
  WriteRegStr HKCU "Software\Classes\.md\OpenWithProgids" "Mardiq.Markdown" ""
  WriteRegStr HKCU "Software\Classes\.markdown\OpenWithProgids" "Mardiq.Markdown" ""
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mardiq" "DisplayName" "Mardiq"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mardiq" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mardiq" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mardiq" "DisplayVersion" "${VERSION}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
Section "Uninstall"
  SetRegView 64
  DeleteRegValue HKCU "Software\RegisteredApplications" "Mardiq"
  DeleteRegKey HKCU "Software\Mardiq\Capabilities"
  DeleteRegKey /ifempty HKCU "Software\Mardiq"
  Delete "$SMPROGRAMS\Mardiq.lnk"
  Delete "$INSTDIR\mardiq.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Classes\Applications\mardiq.exe"
  DeleteRegKey HKCU "Software\Classes\Mardiq.Markdown"
  DeleteRegValue HKCU "Software\Classes\.md\OpenWithProgids" "Mardiq.Markdown"
  DeleteRegValue HKCU "Software\Classes\.markdown\OpenWithProgids" "Mardiq.Markdown"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mardiq"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
