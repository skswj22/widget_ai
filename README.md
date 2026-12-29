# widget_ai

Codex, Claude Code, Antigravity(agy)의 사용량을 한눈에 보여주는 Windows 위젯입니다. 5시간 한도와 주간 한도를 얼마나 썼는지, 언제 초기화되는지 작업을 멈추지 않고 확인할 수 있습니다.

![왼쪽은 세 도구의 사용률을 모아 보는 기본 화면, 오른쪽은 Claude 상세 화면](docs/screenshot.png)

*예시 데이터로 만든 화면입니다. 5H는 5시간 한도, 1W는 주간 한도입니다.*

## 주요 기능

작업표시줄의 빈 자리에는 Codex와 Claude의 5시간 사용률이 항상 보입니다.

```text
Codex    34%
Claude   76%
```

바탕화면 위젯에서는 세 도구의 5시간·주간 사용률과 초기화까지 남은 시간을 함께 봅니다. 카드를 누르면 계정과 플랜, 오늘과 어제 쓴 토큰이 나옵니다. agy는 Gemini 한도만 표시하며 토큰은 집계하지 않습니다.

## 설치와 실행

아직 설치 프로그램은 없습니다. [직접 빌드](#개발)한 뒤 `src-tauri/target/release`에 생긴 두 파일을 같은 폴더에 두고 `widget_ai.exe`를 실행합니다. 권장 위치는 `%LOCALAPPDATA%\Programs\widget_ai`입니다.

| 파일 | 역할 |
| --- | --- |
| `widget_ai.exe` | 위젯 본체 |
| `widget-statusline.exe` | Claude Code의 한도를 위젯에 전달하는 보조 프로그램 |

Windows 11에서 사용하며, 표시할 도구의 CLI(`codex`, `claude`, `agy`)가 설치되고 로그인되어 있어야 합니다. PC를 켤 때 자동으로 실행하려면 `Win+R`에서 `shell:startup`을 열고 `widget_ai.exe`의 바로가기를 넣습니다.

### Claude Code 연결

Claude Code는 사용률을 상태줄로만 알려 줍니다. 위젯에 표시하려면 `~/.claude/settings.json`의 상태줄 명령 앞에 `widget-statusline.exe`를 넣어야 합니다. 기존 상태줄은 그대로 나옵니다. 설정 예시와 되돌리는 방법은 [Claude Code 상태줄 연동](docs/claude-statusline.md)에 있습니다.

연결한 뒤에는 `widget-statusline.exe`를 지우거나 옮기면 상태줄도 나오지 않습니다.

## 사용법

| 하고 싶은 일 | 방법 |
| --- | --- |
| 가려진 위젯 꺼내기 | 작업표시줄 위젯을 누릅니다. 바탕화면 위젯을 꺼 두었다면 작업표시줄 위에 팝업이 열립니다. |
| 팝업 닫기 | 작업표시줄 위젯을 다시 누르거나 바깥을 누릅니다. Esc도 됩니다. |
| 위젯 옮기기 | 카드를 잡고 끕니다. 위치는 저장됩니다. |
| 상세 화면 보기 | 카드를 누릅니다. 뒤로 버튼이나 Esc로 돌아옵니다. |
| 위젯 켜고 끄기, 종료 | 위젯이나 트레이 아이콘을 우클릭합니다. |

작업표시줄 위젯은 가장 넓은 빈 자리를 찾아가므로 열어 둔 창에 따라 위치가 바뀔 수 있습니다. 자리가 좁으면 작게 표시하고, 더 좁거나 전체화면 앱을 쓰는 동안에는 숨깁니다.

## 숫자를 읽는 법

사용률은 남은 양이 아니라 **이미 쓴 양**입니다. `0%`는 실제로 0을 확인한 값이고, `—`는 아직 확인하지 못했거나 초기화 시각이 지나 새 값을 기다리는 상태입니다.

| 도구 | 한도 | 오늘·어제 토큰 |
| --- | --- | --- |
| Codex | 가장 최근에 기록된 세션 | 이 PC의 세션 기록 |
| Claude Code | 상태줄로 받은 최근 값 | 이 PC의 대화 기록 |
| agy | `agy usage --json`의 Gemini 한도 | 표시하지 않음 |

값은 5분마다 다시 조회합니다. Claude 한도는 상태줄이 갱신되면 바로 반영됩니다. Codex와 Claude의 한도는 각 도구를 사용해야 새로 기록되므로, 다른 기기에서 쓴 양은 이 PC에서 다시 사용할 때까지 늦게 보일 수 있습니다. 토큰에는 캐시가 포함되고, 다른 PC에서 쓴 양은 들어가지 않습니다.

## 개인정보

이메일은 `abc***@example.com`처럼 앞 세 글자만 표시하며, 원문을 화면이나 파일에 남기지 않습니다. 위젯이 `%LOCALAPPDATA%\widget_ai`에 직접 저장하는 파일은 두 개입니다.

- `modes.json`: 위젯 표시 여부와 위치
- `claude-limits.json`: Claude의 사용률, 초기화 시각, 받은 시각

## 개발

Tauri 2와 Rust로 만들었습니다. 화면은 HTML·CSS·JavaScript이고, 작업표시줄 위젯은 Win32 창으로 직접 그립니다.

필요한 도구는 다음과 같습니다.

- Node.js 22.12 이상
- Rust 1.88 이상(MSVC)
- Visual Studio의 "C++를 사용한 데스크톱 개발"과 Windows SDK

```powershell
npm install
npm run tauri dev     # 개발 실행
npm run tauri build   # 배포용 실행 파일 생성
```

커밋하기 전에는 아래 검사를 모두 통과해야 합니다. 화면 테스트를 처음 실행한다면 `npx playwright install chromium`이 먼저 필요합니다.

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npx playwright test
```

| 경로 | 내용 |
| --- | --- |
| `src/` | 기본 화면과 상세 화면 |
| `src-tauri/src/providers/` | 도구별 계정과 한도 조회 |
| `src-tauri/src/tokens.rs` | 오늘·어제 토큰 집계 |
| `src-tauri/src/statusline.rs` | Claude 상태줄 전달 |
| `src-tauri/src/refresh.rs` | 주기적인 갱신과 화면 전달 |
| `src-tauri/src/modes.rs` | 표시 모드, 팝업, 메뉴, 위치 저장 |
| `src-tauri/src/windows/` | 작업표시줄 위젯과 위치 계산 |

## 알려진 제한

- 중복 실행을 막지 않아, 앱을 두 번 켜면 위젯도 두 개씩 나옵니다.
- 작업표시줄 자동 숨김, 125% 이상 배율, 보조 모니터, 전체화면 앱은 실제 환경에서 확인하지 못했습니다. 자세한 내용은 [검증 기록](docs/windows-verification.md)에 있습니다.

## 문서

- [요구사항과 조회 실증](docs/01-requirements.md)
- [설계](docs/superpowers/specs/2026-12-29-widget-ai-design.md)
- [구현 계획](docs/superpowers/plans/2026-12-29-widget-ai.md)
- [Windows 실기 검증](docs/windows-verification.md)
- [Claude Code 상태줄 연동](docs/claude-statusline.md)
