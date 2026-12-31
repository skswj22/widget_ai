# widget_ai

Codex, Claude Code, Antigravity(agy)의 사용량을 상시 확인하는 Windows 위젯. 작업 중단 없이 5시간·주간 한도 사용률과 초기화 시각 모니터링 지원.

![왼쪽은 어두운 테마의 기본 화면, 오른쪽은 밝은 테마의 Claude 상세 화면](docs/screenshot.png)

*예시 데이터 기반 화면(좌: 다크 테마 기본 화면, 우: 라이트 테마 Claude 상세 화면 / 5H: 5시간 한도, 1W: 주간 한도).*

## 주요 기능

- **도구 선택 및 순서 지정**: 사용 중인 도구만 선택해 원하는 순서로 배치.
- **작업표시줄 미니 위젯**: `^` 버튼 왼쪽에 상위 2개 도구의 5시간 사용률 상시 표시(1개만 선택 시 둘째 줄 `-` 표시).

```text
Codex    34%
Claude   76%
```

- **바탕화면 위젯**: 선택한 도구의 5시간·주간 사용률 및 초기화까지 남은 시간(5시간 / 주간) 표시.
- **상세 화면**: 카드 클릭 시 계정·플랜, 오늘·최근 7일 토큰 사용량 및 일별 막대그래프 표시(agy 한도는 Gemini 기준).
- **테마 전환**: 다크 테마 및 라이트 테마 지원.

## 설치 및 실행

- **설치 파일**: [릴리스 페이지](https://github.com/skswj22/widget_ai/releases/latest)에서 Windows x64 설치 파일(`widget_ai_…_x64-setup.exe`) 다운로드 후 실행(미서명 파일로 Windows 보안 경고 발생 가능).
- **구성 및 기본 경로**: 위젯 본체와 Claude 상태줄 보조 프로그램 동시 설치, 기본 경로 `%LOCALAPPDATA%\Programs\widget_ai`.
- **앱 내 업데이트**(1.6.0 이상): 새 버전 감지 시 상단 톱니바퀴 아이콘에 초록 점 표시. 설정 화면 상단 카드의 **설치** 클릭 시 다운로드·설치 후 자동 재실행. 앱 실행 시 및 1일 1회 자동 확인, 버전 옆 새로고침 아이콘으로 수동 확인 가능.
- **직접 업데이트**: 기존 위젯 종료 후 동일 폴더에 설치. 이전 버전 선제거 옵션 선택 시에도 Claude 연동 및 자동 실행 유지.
- **실행 환경**: Windows 11, 표시 대상 CLI(`codex`, `claude`, `agy`) 설치 및 로그인 상태 필요.
- **자동 실행**(1.9.0 이상): 설정 화면의 **Windows 시작 시 실행** 활성화 시 Windows 로그인 후 자동 실행(기본값 꺼짐). 이전 안내에 따라 `shell:startup` 폴더에 추가한 바로가기는 삭제 필요(중복 실행 방지).

### 도구 설정

- 최초 실행 시 도구 선택 화면 표시(PC에 설치된 도구 자동 체크).
- 항목 드래그 또는 선택 후 위아래 방향키로 순서 변경, **완료** 클릭 시 적용.
- 이후 변경은 위젯 상단 톱니바퀴 아이콘 클릭 후 설정 화면에서 변경.
- 미선택 도구는 조회 제외. 1.0.0에서 업데이트 시 별도 확인 없이 기존 3개 도구 유지.

### 빠른 조회(선택)

- 위젯 상단 톱니바퀴 → **빠른 조회** 활성화. 기본 1분 주기 조회에 도구별 빠른 방식 추가.
- Claude 사용 시 Claude 설정의 상태줄 변경(기존 상태줄은 그대로 표시, 미반영 시 새 Claude Code 세션 시작 필요). 상세 내용은 [연동과 제거 방법](docs/claude-statusline.md) 참고.
- 해제 시 원래 상태줄 복원 및 1분 조회만 유지.

## 사용법

| 기능 | 조작 방법 |
| --- | --- |
| 가려진 위젯 표시 | 작업표시줄 위젯 클릭(좌우 버튼 동일) 또는 앱 재실행(바탕화면 위젯 비활성 시 작업표시줄 위 팝업 표시) |
| 팝업 닫기 | 작업표시줄 위젯 재클릭, 팝업 바깥 클릭 또는 Esc 입력 |
| 항상 위에 표시 | 바탕화면 위젯 상단 핀 아이콘 클릭(재클릭 시 해제, 상태 자동 저장) |
| 위젯 이동 | 카드 또는 상단 빈 공간 드래그(화면 가장자리 근접 시 빈틈없이 흡착, 안쪽 드래그 시 해제, 위치 자동 저장) |
| 상세 화면 전환 | 카드 클릭(뒤로 버튼 또는 Esc로 복귀) |
| 새로고침(1.11.0 이상) | 위젯 상단 새로고침 아이콘 클릭(표시 중인 도구 전체 즉시 조회, 조회 중 아이콘 회전) |
| 도구 및 순서 변경 | 위젯 상단 톱니바퀴 아이콘 클릭(취소는 Esc, 좌측 하단 버전 클릭 시 GitHub 저장소 이동) |
| 테마 변경 | 설정 화면 하단 해(라이트)·달(다크) 아이콘 클릭(작업표시줄 위젯은 Windows 설정 추종) |
| 위젯 표시 전환 및 종료 | 위젯 상단 모니터(바탕화면 위젯)·작업표시줄·전원(종료) 아이콘 클릭(두 위젯 중 최소 1개 상시 유지). 트레이 아이콘 메뉴에서도 가능 |

- 작업표시줄 위젯은 `^` 버튼 바로 왼쪽에 고정(앱 실행·종료에 영향 없음, 트레이 아이콘 수 변경 시에만 `^` 버튼과 함께 이동).
- 전체화면 앱 실행 중 자동 숨김.

## 지표 해석

- 사용률은 잔여량이 아닌 **누적 사용량** 기준(소수점 반올림).
- `0%`: 조회 값 0.5% 미만 / `—`: 미확인 상태 또는 초기화 시각 경과 후 갱신 대기.
- **경고 색**: 80% 초과 시 주황(점선 밑줄), 90% 초과 시 빨강(실선 밑줄). 반올림 전 값 기준이며 작업표시줄 위젯에도 적용.
- **확인 시각**: 상세 화면 하단에 `방금 확인`, `3분 전 확인` 형식으로 표시.
- **조회 실패**: 마지막 확인 후 3분 경과 시 상세 화면에 `조회 실패 · 8분 전 값`, 카드 좌측 하단에 `8분 전 값` 표시. 표시할 값이 없는 경우 즉시 `조회 실패` 표시.

| 도구 | 한도 출처(1분 주기) | 빠른 조회 사용 시 | 오늘·주간 토큰 |
| --- | --- | --- | --- |
| Codex | `codex app-server` 계정 한도 | 세션 기록 확인, 1초 안팎 | 로컬 세션 기록 |
| Claude Code | `claude -p "/usage"` 계정 한도 | 상태줄 수신, 1~2초 | 로컬 대화 기록 |
| agy | `agy usage --json` Gemini 한도 | 응답 직후 즉시 조회, 약 8~12초 | 로컬 대화 기록(CLI) |

- 한도는 각 도구 서버의 계정 전체 기준이며 조회 시 토큰 미소모.
- 빠른 조회는 이 PC의 사용량에만 적용. 타 PC 사용량은 1분 주기 갱신, 토큰 합계는 한도 조회 시 함께 갱신.
- agy 빠른 조회는 응답 감지 시 대화 기록 파일 길이만 확인(최소 조회 간격 15초).
- 새로고침 연속 클릭 시 조회 시작 후 15초 이내 도구는 재조회 제외. 조회 실패로 대기 중인 Claude는 실패 후 1분 경과 시 즉시 재조회 가능.
- 한도 조회 실패 시 마지막 값 유지(초기화 시각 경과 또는 계정 미확인 시 제외). Codex는 빠른 조회 기록으로 보완, Claude는 5분 뒤 재시도.
- 막대그래프는 최근 7일의 일별 토큰 표시(도구별 최다 사용일 기준 높이). 막대에 마우스를 올리면 전체 숫자 표시.
- 주간 토큰은 오늘 포함 최근 7일 합계(주간 한도 초기화 시점과 상이 가능, 캐시 포함, 타 PC 사용량 제외).
- agy 토큰은 CLI 대화 기록의 입력·출력·캐시 합계(Antigravity 앱·IDE 사용량 제외, 사고 토큰의 출력 포함 여부 미확인). 토큰 수를 기록하지 않는 이전 버전 CLI는 `0` 표시.

## 개인정보 및 저장 파일

- 이메일은 `abc***@example.com` 형식으로 앞 3글자만 표시(원문 화면·파일 미저장).
- 새 버전 확인 시 GitHub 공개 릴리스 정보만 조회(사용량·계정 정보 미전송). 다운로드한 설치 파일은 SHA-256 일치 시에만 실행.
- `%LOCALAPPDATA%\widget_ai` 저장 파일 3종:
  - `modes.json`: 위젯 표시 여부, 위치, 흡착 면, 선택 도구 및 순서, 테마, 빠른 조회 및 항상 위 여부
  - `claude-limits.json`: Claude 사용률, 초기화 시각, 수신 시각
  - `claude-link.json`: 빠른 조회 활성화 시 백업한 기존 상태줄 설정(해제 시 복원용)

## 개발 환경

- **기술 스택**: Tauri 2, Rust, HTML·CSS·JavaScript, Win32(작업표시줄 위젯 직접 렌더링).
- **필수 도구**:
  - Node.js 22.12 이상
  - Rust 1.88 이상(MSVC)
  - Visual Studio "C++를 사용한 데스크톱 개발" 워크로드 및 Windows SDK

```powershell
npm install
npm run tauri dev        # 개발 실행
npm run build:installer  # release/bundle/nsis에 설치 파일 생성
```

- 커밋 전 필수 검증 항목(최초 화면 테스트 전 `npx playwright install chromium` 실행 필요):

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npx playwright test
```

| 경로 | 역할 |
| --- | --- |
| `src/` | 기본·상세·설정 화면 및 로고 |
| `src-tauri/src/usage/` | 도구별 계정·한도 조회, 토큰 집계, 주기 갱신 |
| `src-tauri/src/claude/` | Claude 상태줄 전달, 연결 및 복원 |
| `src-tauri/src/ui/` | 작업표시줄 위젯, 창 위치, 팝업·메뉴, 도구 설정 |
| `src-tauri/src/bin/` | 상태줄 보조 프로그램 |
| `src-tauri/installer/`, `scripts/` | 설치 프로그램 구성 및 빌드 스크립트 |
| `src-tauri/tests/`, `tests/` | 상태줄, 화면, 설치 프로그램 검증 테스트 |
| `docs/` | 설계 문서, 검증 기록, 상태줄 연동 안내 |

## 알려진 제한

- Claude 한도는 `/usage`의 영문 출력 파싱 기반. Claude Code 출력 문구 변경 시 파싱 실패 가능(이 경우 상태줄 수신 값만 표시).
- 시작 메뉴 호출 직후 작업표시줄 위젯이 일시적으로 가려질 수 있음(화면 클릭 시 복구).
- 작업표시줄 자동 숨김, 125% 이상 배율, 보조 모니터, 전체화면 앱은 실기 미검증. 상세 내용은 [검증 기록](docs/windows-verification.md) 참고.

## 문서

- 설계: [전체 구성](docs/superpowers/specs/2026-12-29-widget-ai-design.md), [설치와 Claude 연동](docs/superpowers/specs/2026-12-29-installer-claude-link-design.md), [계정 전환](docs/superpowers/specs/2026-12-29-account-reset-design.md), [도구 고르기](docs/superpowers/specs/2026-12-29-tool-picker-design.md), [가장자리 붙기](docs/superpowers/specs/2026-12-29-edge-snap-design.md), [테마와 설정 개편](docs/superpowers/specs/2026-12-30-theme-settings-design.md), [Codex 실시간 반영](docs/superpowers/specs/2026-12-30-codex-live-design.md), [agy 바로 조회](docs/superpowers/specs/2026-12-30-agy-live-design.md), [빠른 조회](docs/superpowers/specs/2026-12-30-fast-query-design.md), [Windows 시작 시 실행](docs/superpowers/specs/2026-12-30-autostart-design.md), [확인 시각과 경고 색](docs/superpowers/specs/2026-12-30-freshness-warning-design.md), [수동 새로고침](docs/superpowers/specs/2026-12-30-manual-refresh-design.md), [7일 막대그래프](docs/superpowers/specs/2026-12-31-daily-chart-design.md)
- [Windows 실기 검증](docs/windows-verification.md)
- [Claude Code 상태줄 연동](docs/claude-statusline.md)
- [코드 서명 조사](docs/code-signing.md)

## 라이선스

[Apache License 2.0](LICENSE) 적용. 화면 내 Codex, Claude, Antigravity, GitHub 로고의 권리는 각 사에 귀속.
