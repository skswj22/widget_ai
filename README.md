# widget_ai

Codex, Claude Code, Antigravity(agy)의 사용량을 한눈에 보여주는 Windows 위젯입니다. 5시간 한도와 주간 한도를 얼마나 썼는지, 언제 초기화되는지 작업을 멈추지 않고 확인할 수 있습니다.

![왼쪽은 어두운 테마의 기본 화면, 오른쪽은 밝은 테마의 Claude 상세 화면](docs/screenshot.png)

*예시 데이터로 만든 화면입니다. 왼쪽은 어두운 테마, 오른쪽은 밝은 테마입니다. 5H는 5시간 한도, 1W는 주간 한도입니다.*

## 주요 기능

쓰는 도구만 골라 원하는 순서로 볼 수 있습니다. 작업표시줄의 `^` 버튼 왼쪽에는 앞 두 도구의 5시간 사용률이 항상 보입니다. 하나만 고르면 둘째 줄은 `-`로 표시합니다.

```text
Codex    34%
Claude   76%
```

바탕화면 위젯에서는 고른 도구의 5시간·주간 사용률과 초기화까지 남은 시간(5시간 / 주간)을 함께 봅니다. 카드를 누르면 계정과 플랜, 오늘과 최근 7일 동안 쓴 토큰이 나옵니다. agy는 Gemini 한도만 표시하며 토큰은 집계하지 않습니다. 화면은 어두운 테마와 밝은 테마 중에서 고를 수 있습니다.

## 설치와 실행

[릴리스 페이지](https://github.com/skswj22/widget_ai/releases/latest)에서 Windows x64용 설치 파일(`widget_ai_…_x64-setup.exe`)을 내려받아 실행합니다. 서명하지 않은 파일이라 Windows 보안 경고가 뜰 수 있습니다. 위젯과 Claude 상태줄 보조 프로그램이 함께 설치됩니다. 기본 위치는 `%LOCALAPPDATA%\Programs\widget_ai`입니다. 기존 사용자는 위젯을 종료한 뒤 같은 폴더에 설치합니다. 설치 화면에서 이전 버전을 먼저 제거하도록 골라도 Claude 연동은 유지됩니다.

Windows 11에서 사용하며, 표시할 도구의 CLI(`codex`, `claude`, `agy`)가 설치되어 있고 로그인한 상태여야 합니다. PC를 켤 때 자동으로 실행하려면 `Win+R`에서 `shell:startup`을 열고 `widget_ai.exe`의 바로가기를 넣습니다.

### 도구 고르기

처음 실행하면 사용할 도구를 묻습니다. 이 PC에 설치된 도구는 미리 체크되어 있습니다. 줄을 끌어 순서를 정하고 **완료**를 누릅니다. 줄을 선택하고 위아래 방향키를 눌러도 순서가 바뀝니다. 나중에 바꾸려면 위젯을 우클릭하고 **설정...** 을 선택합니다. 고르지 않은 도구는 조회하지 않습니다. 1.0.0에서 업데이트하면 묻지 않고 세 도구를 그대로 표시합니다.

### Claude Code 상태줄 연결(선택)

위젯을 우클릭해 **설정...** 을 열고 **Claude 실시간 연동**을 켭니다. 기존 상태줄을 유지하면서 Claude Code 응답 후 1~2초 안에 사용률을 반영합니다. 반영되지 않으면 새 Claude Code 세션을 엽니다. 끄면 원래 상태줄로 돌아가고 2분마다 사용률을 조회합니다. [연동과 제거 방법](docs/claude-statusline.md)

## 사용법

| 하고 싶은 일 | 방법 |
| --- | --- |
| 가려진 위젯 꺼내기 | 작업표시줄 위젯을 누르거나 앱을 다시 실행합니다. 바탕화면 위젯을 꺼 두었다면 작업표시줄 위에 팝업이 열립니다. |
| 팝업 닫기 | 작업표시줄 위젯을 다시 누르거나 바깥을 누릅니다. Esc 키로도 닫을 수 있습니다. |
| 위젯 옮기기 | 카드를 잡고 끕니다. 화면 가장자리에 가까워지면 빈틈없이 붙고, 안쪽으로 당기면 떨어집니다. 위치는 저장됩니다. |
| 상세 화면 보기 | 카드를 누릅니다. 뒤로 버튼이나 Esc로 돌아옵니다. |
| 도구와 순서 바꾸기 | 위젯이나 트레이 아이콘을 우클릭하고 **설정...** 을 선택합니다. 저장하지 않으려면 Esc를 누릅니다. 왼쪽 아래의 버전을 누르면 GitHub 저장소가 열립니다. |
| 밝은 화면으로 바꾸기 | **설정...** 아래쪽의 해 아이콘을 누릅니다. 달 아이콘을 누르면 어두운 화면으로 돌아갑니다. 작업표시줄 위젯은 Windows 설정을 따릅니다. |
| 위젯 켜고 끄기, 종료 | 위젯이나 트레이 아이콘을 우클릭합니다. 두 위젯 중 하나는 항상 켜져 있으며, 모두 닫으려면 **종료**를 선택합니다. |

작업표시줄 위젯은 항상 `^` 버튼 바로 왼쪽에 있습니다. 앱을 열고 닫아도 움직이지 않고, 트레이 아이콘 수가 바뀔 때만 `^` 버튼과 함께 움직입니다. 전체화면 앱을 쓰는 동안에는 숨깁니다.

## 숫자를 읽는 법

사용률은 남은 양이 아니라 **이미 쓴 양**입니다. 소수점 아래는 반올림합니다. `0%`는 조회한 값이 0.5% 미만이라는 뜻이고, `—`는 아직 확인하지 못했거나 초기화 시각이 지나 새 값을 기다리는 상태입니다.

| 도구 | 한도 | 갱신 주기 | 오늘·주간 토큰 |
| --- | --- | --- | --- |
| Codex | `codex app-server`의 계정 한도 | 1분 | 이 PC의 세션 기록 |
| Claude Code | `claude -p "/usage"`의 계정 한도와 상태줄 | 2분, 상태줄은 1~2초 | 이 PC의 대화 기록 |
| agy | `agy usage --json`의 Gemini 한도 | 2분 | 표시하지 않음 |

한도는 각 도구의 서버에서 받은 계정 전체 값이고, 조회할 때 토큰을 쓰지 않습니다. Codex를 조회하지 못하면 이 PC의 최근 세션 기록을 대신 쓰고, Claude를 조회하지 못하면 마지막 값을 유지한 채 5분 뒤에 다시 시도합니다. 주간 토큰은 오늘을 포함한 최근 7일 합계이므로 주간 한도의 초기화 시점과는 맞지 않을 수 있습니다. 토큰에는 캐시가 포함되고, 다른 PC에서 쓴 양은 들어가지 않습니다.

## 개인정보

이메일은 `abc***@example.com`처럼 앞 세 글자만 표시하며, 원문을 화면이나 파일에 남기지 않습니다. 위젯이 `%LOCALAPPDATA%\widget_ai`에 직접 저장하는 파일은 세 개입니다.

- `modes.json`: 위젯 표시 여부와 위치, 화면에 붙은 면, 고른 도구와 순서, 테마
- `claude-limits.json`: Claude의 사용률, 초기화 시각, 받은 시각
- `claude-link.json`: Claude 실시간 연동을 켤 때 저장하는 원래 상태줄 설정. 연동을 끄면 이 설정으로 되돌립니다.

## 개발

Tauri 2와 Rust로 만들었습니다. 화면은 HTML·CSS·JavaScript이고, 작업표시줄 위젯은 Win32 창으로 직접 그립니다.

필요한 도구는 다음과 같습니다.

- Node.js 22.12 이상
- Rust 1.88 이상(MSVC)
- Visual Studio의 "C++를 사용한 데스크톱 개발"과 Windows SDK

```powershell
npm install
npm run tauri dev     # 개발 실행
npm run build:installer  # release/bundle/nsis에 설치 파일 생성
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
| `src/` | 기본·상세·설정 화면, 로고 |
| `src-tauri/src/usage/` | 도구별 계정과 한도 조회, 토큰 집계, 주기적인 갱신 |
| `src-tauri/src/claude/` | Claude 상태줄 전달, 실시간 연동 켜기와 복원 |
| `src-tauri/src/ui/` | 작업표시줄 위젯, 창 위치, 팝업과 메뉴, 도구 설정 |
| `src-tauri/src/bin/` | 상태줄 보조 프로그램 |
| `src-tauri/installer/`, `scripts/` | 설치 프로그램 설정과 빌드 |
| `src-tauri/tests/`, `tests/` | 상태줄, 화면, 설치 프로그램 검사 |
| `docs/` | 설계, 검증 기록, 상태줄 연동 안내 |

## 알려진 제한

- Claude 한도는 `/usage`가 출력하는 영어 문장에서 읽습니다. Claude Code가 문구를 바꾸면 읽지 못할 수 있으며, 이때는 상태줄로 받은 값만 표시합니다.
- 시작 메뉴를 연 뒤 작업표시줄 위젯이 잠시 가려질 수 있습니다. 화면을 한 번 누르면 다시 보입니다.
- 작업표시줄 자동 숨김, 125% 이상 배율, 보조 모니터, 전체화면 앱은 실제 환경에서 확인하지 못했습니다. 자세한 내용은 [검증 기록](docs/windows-verification.md)에 있습니다.

## 문서

- 설계: [전체 구성](docs/superpowers/specs/2026-12-29-widget-ai-design.md), [설치와 Claude 연동](docs/superpowers/specs/2026-12-29-installer-claude-link-design.md), [계정 전환](docs/superpowers/specs/2026-12-29-account-reset-design.md), [도구 고르기](docs/superpowers/specs/2026-12-29-tool-picker-design.md), [가장자리 붙기](docs/superpowers/specs/2026-12-29-edge-snap-design.md), [테마와 설정 개편](docs/superpowers/specs/2026-12-30-theme-settings-design.md)
- [Windows 실기 검증](docs/windows-verification.md)
- [Claude Code 상태줄 연동](docs/claude-statusline.md)

## 라이선스

[Apache License 2.0](LICENSE)을 따릅니다. 화면에 쓰인 Codex, Claude, Antigravity, GitHub 로고의 권리는 각 회사에 있습니다.
