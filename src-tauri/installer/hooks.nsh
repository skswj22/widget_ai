; Tauri defaults to $LOCALAPPDATA\widget_ai, which is where the app keeps its data.
; Correct it before the directory page so the page shows the folder that is really used.
!define MUI_CUSTOMFUNCTION_GUIINIT WidgetDefaultDirectory
!macro WIDGET_DEFAULT_DIRECTORY
  ${If} $INSTDIR == "$LOCALAPPDATA\widget_ai"
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\widget_ai"
  ${EndIf}
!macroend
Function WidgetDefaultDirectory
  !insertmacro WIDGET_DEFAULT_DIRECTORY
FunctionEnd

; Claude Code starts the helper for every status line update. A running program cannot be
; replaced or deleted, so wait for a gap and otherwise move it out of the way.
!macro WIDGET_FREE_HELPER
  ${For} $1 1 12
    ClearErrors
    Delete "$INSTDIR\widget-statusline.exe"
    ${IfNot} ${Errors}
      ${Break}
    ${EndIf}
    Sleep 250
  ${Next}
  ${If} ${FileExists} "$INSTDIR\widget-statusline.exe"
    GetTempFileName $1
    Delete $1
    Rename "$INSTDIR\widget-statusline.exe" $1
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; A silent install has no pages.
  ${If} ${Silent}
    !insertmacro WIDGET_DEFAULT_DIRECTORY
    SetOutPath "$INSTDIR"
  ${EndIf}
  ; Cancelling here has to leave the helper in place, so ask before touching it.
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro WIDGET_FREE_HELPER
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ClearErrors
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --finish-install' $0
  ${If} ${Errors}
  ${OrIf} $0 != 0
    MessageBox MB_OK|MB_ICONEXCLAMATION "설치가 완료되었으나 Claude 실시간 연동을 다시 활성화하지 못했습니다. 위젯을 우클릭하여 Claude 실시간 연동을 선택하십시오." /SD IDOK
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode != 1
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    ; An installer that replaces an older version runs the uninstaller in place. Any other
    ; uninstall runs from a temporary copy. The installer links again when it finishes.
    StrCpy $1 ""
    ${If} $EXEDIR == $INSTDIR
      StrCpy $1 " --reinstalling"
    ${EndIf}
    ClearErrors
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --prepare-uninstall$1' $0
    ${If} ${Errors}
    ${OrIf} $0 != 0
      MessageBox MB_OK|MB_ICONSTOP "Claude 상태줄을 복원하지 못해 제거를 중단했습니다.$\n$\n위젯을 다시 실행하여 Claude 실시간 연동을 해제한 뒤 제거하십시오. 문제가 지속되면 Claude 설정 파일(settings.json)의 statusLine에서 widget-statusline.exe를 삭제하십시오." /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
    !insertmacro WIDGET_FREE_HELPER
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Tauri's "Delete the application data" only knows the folder named after the bundle id.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode != 1
    ReadEnvStr $1 LOCALAPPDATA ; where the app looks too
    Delete "$1\widget_ai\modes.json"
    Delete "$1\widget_ai\claude-limits.json"
    Delete "$1\widget_ai\claude-link.lock"
    RMDir "$1\widget_ai"
  ${EndIf}
!macroend
