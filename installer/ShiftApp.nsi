Unicode true
RequestExecutionLevel user
ManifestDPIAware true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "WordFunc.nsh"
!include "x64.nsh"

!ifdef TEST_ROOT
  !define ROOT "${TEST_ROOT}"
  !define PRODUCT "ShiftAppFixture"
  !define KEY "Software\ShiftAppSetupFixture"
!else
  !define ROOT "$LOCALAPPDATA\Programs\ShiftApp"
  !define PRODUCT "ShiftApp"
  !define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ShiftApp"
!endif
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
Name "ShiftApp ${VERSION}"
OutFile "${OUTPUT}"
InstallDir "${ROOT}"
Icon "..\apps\panel\src-tauri\icons\icon.ico"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "ShiftApp"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "ShiftApp Setup"
VIAddVersionKey "LegalCopyright" "ShiftApp contributors"
SetCompressor /SOLID lzma
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "ShiftApp ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "Установка для текущего пользователя Windows x64. Если ShiftApp уже установлен, программа обновится. Правила, история и настройки сохранятся.$\r$\n$\r$\nДля панели нужен Microsoft Edge WebView2. Перед обновлением заверши ShiftApp через меню в трее."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!ifndef TEST_ROOT
  !define MUI_FINISHPAGE_RUN "$INSTDIR\app\ShiftApp.exe"
!endif
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

Var stage
Var mutex
!macro Init PREFIX
Function ${PREFIX}.onInit
  SetShellVarContext current
  ; Never accept an arbitrary installation target via /D.
  StrCpy $INSTDIR "${ROOT}"
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Для ShiftApp нужна 64-разрядная Windows." /SD IDOK
    Abort
  ${EndIf}
  System::Call 'kernel32::CreateMutexW(p 0,i 0,w "Local\${PRODUCT}.Installer") p.r0 ?e'
  Pop $1
  StrCpy $mutex $0
  ${If} $1 = 183
    Abort
  ${EndIf}
  !ifndef TEST_ROOT
    check_running:
    FindWindow $0 "ShiftApp.Core" "ShiftApp"
    ${If} $0 != 0
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Выйди из ShiftApp через меню в трее и нажми «Повторить». Заверши активные задачи агентов перед обновлением." /SD IDCANCEL IDRETRY check_running
      Abort
    ${EndIf}
  !endif
FunctionEnd
!macroend
!insertmacro Init ""
!insertmacro Init "un"

; Only remove files distributed by this installer.
!macro RemoveApp DIR
  Delete "${DIR}\ShiftApp.exe"
  Delete "${DIR}\shift-mcp.exe"
  Delete "${DIR}\shift-fps.exe"
  Delete "${DIR}\shift-ui.exe"
  Delete "${DIR}\PresentMon-2.6.1-x64.exe"
  Delete "${DIR}\CheckUpdate.exe"
  Delete "${DIR}\licenses\PresentMon.txt"
  Delete "${DIR}\licenses\OFL.txt"
  Delete "${DIR}\licenses\Onest-OFL.txt"
  Delete "${DIR}\licenses\FONTLOG.txt"
  Delete "${DIR}\licenses\panel.txt"
  RMDir "${DIR}\licenses"
  RMDir "${DIR}"
!macroend

Section
  ReadRegStr $0 HKCU "${KEY}" "DisplayVersion"
  ${If} $0 != ""
    ${VersionCompare} "$0" "${VERSION}" $1
    ${If} $1 == 1
      MessageBox MB_YESNO|MB_ICONQUESTION "Уже установлена версия $0. Вернуться к ${VERSION}?" /SD IDNO IDYES proceed
      Abort
    ${EndIf}
  ${Else}
    IfFileExists "$INSTDIR\app\*.*" conflict +1
  ${EndIf}
  proceed:
  IfFileExists "$INSTDIR\previous\*.*" conflict +1
  CreateDirectory "$INSTDIR"
  ClearErrors
  GetTempFileName $stage "$INSTDIR"
  IfErrors failed
  Delete "$stage"
  SetOutPath "$stage"
  File "${PAYLOAD}\ShiftApp.exe"
  File "${PAYLOAD}\shift-ui.exe"
  File "${PAYLOAD}\shift-mcp.exe"
  File "${PAYLOAD}\shift-fps.exe"
  File "${PAYLOAD}\PresentMon-2.6.1-x64.exe"
  File "${UPDATER}"
  SetOutPath "$stage\licenses"
  File "${PAYLOAD}\licenses\*.txt"
  SetOutPath "$INSTDIR"
  IfErrors clean
  IfFileExists "$INSTDIR\app\*.*" 0 activate
  Rename "$INSTDIR\app" "$INSTDIR\previous"
  IfErrors clean
  activate:
  Rename "$stage" "$INSTDIR\app"
  IfErrors 0 register
  Rename "$INSTDIR\previous" "$INSTDIR\app"
  clean:
  !insertmacro RemoveApp "$stage"
  failed:
  MessageBox MB_OK|MB_ICONSTOP "Не удалось заменить файлы. Закрой ShiftApp и подключённые клиенты MCP, затем повтори установку." /SD IDOK
  Abort
  conflict:
  MessageBox MB_OK|MB_ICONSTOP "В каталоге установки остались файлы. Проверь $INSTDIR перед повторной установкой." /SD IDOK
  Abort
  register:
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "ShiftApp"
  WriteRegStr HKCU "${KEY}" "Publisher" "whitewolf06"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\app\ShiftApp.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  !ifndef TEST_ROOT
    CreateDirectory "$SMPROGRAMS\ShiftApp"
    CreateShortcut "$SMPROGRAMS\ShiftApp\ShiftApp.lnk" "$INSTDIR\app\ShiftApp.exe"
    CreateShortcut "$SMPROGRAMS\ShiftApp\Проверить обновления.lnk" "$INSTDIR\app\CheckUpdate.exe"
  !endif
  IfErrors 0 done
  !insertmacro RemoveApp "$INSTDIR\app"
  Rename "$INSTDIR\previous" "$INSTDIR\app"
  Goto failed
  done:
  IfFileExists "$INSTDIR\previous\ShiftApp.exe" 0 +2
  Call RemovePrevious
SectionEnd

Function RemovePrevious
  !insertmacro RemoveApp "$INSTDIR\previous"
FunctionEnd

Section "Uninstall"
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  ${If} $0 != "$INSTDIR"
    Abort
  ${EndIf}
  ClearErrors
  Rename "$INSTDIR\app" "$INSTDIR\previous"
  IfErrors 0 +3
  MessageBox MB_OK|MB_ICONSTOP "Закрой ShiftApp и клиенты MCP, затем повтори удаление." /SD IDOK
  Abort
  !ifndef TEST_ROOT
    ReadRegStr $0 HKCU "${RUN}" "ShiftApp"
    ${If} $0 == '"$INSTDIR\app\ShiftApp.exe"'
      DeleteRegValue HKCU "${RUN}" "ShiftApp"
    ${EndIf}
    Delete "$SMPROGRAMS\ShiftApp\ShiftApp.lnk"
    Delete "$SMPROGRAMS\ShiftApp\Проверить обновления.lnk"
    RMDir "$SMPROGRAMS\ShiftApp"
  !endif
  !insertmacro RemoveApp "$INSTDIR\previous"
  DeleteRegKey HKCU "${KEY}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
