; Stand-in for the installer Tauri generates: same order of hooks and defines, no shortcuts.
; The registry key it uses is a temporary one from installer.ps1.
Unicode true
RequestExecutionLevel user
!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh
Name "widget hook test"

!ifdef STUB
  ; Stands in for widget_ai.exe: records how it was called, fails when asked to.
  OutFile "${OUT}\app.exe"
  SilentInstall silent
  Section
    ${GetParameters} $0
    FileOpen $1 "${OUT}\calls.log" a
    FileSeek $1 0 END
    FileWrite $1 "$0$\r$\n"
    FileClose $1
    ${If} ${FileExists} "${OUT}\fail"
      SetErrorLevel 1
    ${EndIf}
  SectionEnd
!else
  !macro CheckIfAppIsRunning path name
  !macroend
  !include "${HOOKS}"
  ; Tauri defines these after the hooks too, so a function in the hooks cannot use them.
  !define PRODUCTNAME "widget_ai"
  !define MAINBINARYNAME "app"
  Var UpdateMode
  Var DeleteAppDataCheckboxState
  OutFile "${OUT}\setup.exe"
  InstallDir "$LOCALAPPDATA\widget_ai"
  !insertmacro MUI_PAGE_DIRECTORY
  !insertmacro MUI_PAGE_INSTFILES
  !insertmacro MUI_UNPAGE_INSTFILES
  !insertmacro MUI_LANGUAGE "English"

  Function .onInit
    ${GetParameters} $0
    ${GetOptions} $0 "/DEFAULTDIR" $1
    ${IfNot} ${Errors}
      ; The page version of the same check, without creating the folder.
      Call WidgetDefaultDirectory
      FileOpen $1 "${OUT}\default.txt" w
      FileWrite $1 $INSTDIR
      FileClose $1
      Abort
    ${EndIf}
    ${GetOptions} $0 "/REPLACE" $1
    ${IfNot} ${Errors}
      ; The window opens, then the user lets the previous version be uninstalled first.
      Call WidgetDefaultDirectory
      DeleteRegValue HKCU "${WIDGET_RUN_KEY}" "widget_ai"
    ${EndIf}
  FunctionEnd

  Section Install
    SetOutPath $INSTDIR
    !insertmacro NSIS_HOOK_PREINSTALL
    File "${OUT}\app.exe"
    File "/oname=widget-statusline.exe" "${OUT}\app.exe"
    WriteUninstaller "$INSTDIR\uninstall.exe"
    !insertmacro NSIS_HOOK_POSTINSTALL
  SectionEnd

  Function un.onInit
    ${GetParameters} $0
    ${GetOptions} $0 "/UPDATE" $UpdateMode
    ${IfNot} ${Errors}
      StrCpy $UpdateMode 1
    ${EndIf}
    ${GetOptions} $0 "/DELETEAPPDATA" $DeleteAppDataCheckboxState
    ${IfNot} ${Errors}
      StrCpy $DeleteAppDataCheckboxState 1
    ${EndIf}
  FunctionEnd

  Section Uninstall
    !insertmacro NSIS_HOOK_PREUNINSTALL
    Delete "$INSTDIR\app.exe"
    Delete "$INSTDIR\widget-statusline.exe"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    !insertmacro NSIS_HOOK_POSTUNINSTALL
  SectionEnd
!endif
