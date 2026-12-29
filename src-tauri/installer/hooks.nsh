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

!macro NSIS_HOOK_PREINSTALL
  ; A silent install has no pages.
  ${If} ${Silent}
    !insertmacro WIDGET_DEFAULT_DIRECTORY
    SetOutPath "$INSTDIR"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ClearErrors
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --finish-install' $0
  ${If} ${Errors}
  ${OrIf} $0 != 0
    MessageBox MB_OK|MB_ICONEXCLAMATION "설치는 끝났지만 Claude 실시간 연동을 다시 켜지 못했습니다. 위젯을 우클릭하고 Claude 실시간 연동을 선택해 주세요." /SD IDOK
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
      MessageBox MB_OK|MB_ICONSTOP "Claude 상태줄을 복원하지 못해 제거를 중단했습니다.$\n$\n위젯을 다시 실행해 Claude 실시간 연동을 끈 뒤 제거해 주세요. 그래도 안 되면 Claude 설정 파일(settings.json)의 statusLine에서 widget-statusline.exe를 지워 주세요." /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${EndIf}
!macroend
