# Claude Code 상태줄 연동

위젯은 2분마다 `claude -p "/usage"`로 한도를 조회하므로 이 연동은 선택 사항이다. 연동하면 이 PC에서 Claude Code를 쓰는 동안 값이 1~2초 안에 반영된다.

Claude Code가 응답 후 상태줄로 보내는 5H·1W 한도를 위젯에 전달한다. 쉬고 있던 세션이 오래된 값을 보내면 무시한다. 첫 응답 전에는 한도를 알 수 없으며, 초기화 시각을 지나면 새 값이 올 때까지 대시를 표시한다.

## 임시 세션에서 확인

1. `npm run tauri build`로 만든 `src-tauri/target/release/widget-statusline.exe`를 위젯과 같은 폴더에 둔다. 아래 예시의 절대 경로를 실제 위치로 바꾼다.
2. 기존 상태줄이 있다면 실행 파일 뒤에 기존 프로그램과 인수를 전달한다. 기존 명령이 PowerShell 스크립트인 경우의 예시다.

```json
{
  "statusLine": {
    "type": "command",
    "command": "\"C:/Apps/widget_ai/widget-statusline.exe\" pwsh.exe -NoProfile -File \"C:/Scripts/statusline.ps1\""
  }
}
```

3. 기존 상태줄이 없으면 실행 파일 경로만 지정한다. 임시 설정 파일을 별도로 저장하고 `claude --settings C:/Temp/widget-settings.json`으로 시작한다.
4. 첫 응답 후 기존 상태줄과 위젯의 5H·1W를 비교한다. `%LOCALAPPDATA%/widget_ai/claude-limits.json`에는 관측 시각, 사용률, 초기화 시각만 저장한다.
5. 계속 사용하려면 기존 설정을 백업하고 `~/.claude/settings.json`의 statusLine 항목만 수정한다. 복구 시 원래 항목을 되돌리거나 새로 추가한 항목을 제거하고 새 세션을 연다. 앱은 사용자 설정을 자동 변경하지 않는다.
