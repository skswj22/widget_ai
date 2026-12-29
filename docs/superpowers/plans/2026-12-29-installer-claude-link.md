# Windows 설치 파일과 Claude 실시간 연동 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**상태:** 1.0.0에 구현 완료. 아래 체크박스는 갱신하지 않았다.

**Goal:** Windows에서 설치 파일 하나로 위젯을 설치하고, 우클릭 메뉴에서 Claude 실시간 연동을 켜거나 끌 수 있게 한다.

**Architecture:** Tauri NSIS 설치 파일에 기존 위젯과 콘솔 보조 프로그램을 함께 넣는다. Rust가 Claude 사용자 설정의 상태줄 항목만 관리하고, 기존 명령을 보조 프로그램에 전달한다. 업데이트는 연결을 보존하며, 제거는 보조 프로그램 삭제 전에 연결 해제를 확인한다.

**Tech Stack:** Windows 11 x64, Rust MSVC, Tauri 2, NSIS, PowerShell, npm, serde_json, tempfile.

**Spec:** [설치 및 연동 설계](../specs/2026-12-29-installer-claude-link-design.md) · [기존 연동](../../claude-statusline.md) · [실기 기록](../../windows-verification.md)

## Global Constraints

- 기준 커밋 `bbbdaba`. 계정 전환 문서의 기존 변경은 별도 작업이다. 이 계획에서 작업표시줄 배치, 사용률 계산, 계정 전환을 수정하지 않는다.
- 기본 설치 경로는 `%LOCALAPPDATA%\Programs\widget_ai\`다. `widget_ai.exe`와 `widget-statusline.exe`는 같은 빌드에서 생성한다. 보조 프로그램은 콘솔 실행 파일로 유지한다.
- 신규 설치는 연동이 꺼져 있으며 Claude 설정 파일을 생성하거나 수정하지 않는다. 기존 사용자의 연결은 유지한다. 기본 2분 조회와 기존 상태줄 동작을 보존한다.
- 상태줄을 켜는 사용자 동작이 설정 변경의 동의다. 테스트는 임시 폴더와 합성 JSON으로 진행한다. 실제 사용자 설정, 원본 백업, 설치본에 테스트를 실행하지 않는다. 모델 요청을 자동으로 보내지 않는다.
- 사용자 설정의 `statusLine`만 변경한다. 프로젝트·조직 설정은 건드리지 않는다. 원본 JSON, 계정 이메일, 상태줄 입력과 원래 명령을 로그에 남기지 않는다.
- 작업별로 실패를 확인하고 구현 후 재시험한다. 경로별로 변경을 확인하고 `git diff --cached --check`를 통과한 뒤 git-commit 규칙으로 커밋한다. 배포 파일과 개인 설정은 Git에 넣지 않는다.
- 모든 명령은 저장소 루트의 PowerShell 기준이다. 이 PC에서는 `. "$env:LOCALAPPDATA\widget-ai-dev\env.ps1"`로 빌드 환경을 설정하고 `$env:CARGO_TARGET_DIR="$tmp/target"`을 사용한다. 다른 PC는 Cargo 기본 경로를 사용한다.

## Review Focus

1. 연동 중 편집한 다른 Claude 설정이 해제할 때 사라지지 않는다. Task 2의 `preserve_other_edits`.
2. 기존 명령에 공백·한글·따옴표·셸 연산자가 포함돼도 실행 의미와 출력이 보존된다. Task 1의 `forward_quoted_command`.
3. 설정이 깨졌거나 읽은 후 변경되면 덮어쓰지 않는다. Task 2의 `reject_corrupt_or_changed`.
4. 기존 수동 연동을 반복해서 켜거나 업데이트해도 보조 프로그램을 중복 연결하지 않는다. Task 3의 `adopt_existing_once`.
5. 제거 중 설정 복원에 실패하면 보조 프로그램을 삭제하지 않고 다시 시도할 수 있다. Task 5의 `block_uninstall_on_restore_failure`.

## 파일 구성

| 파일 | 역할 |
| --- | --- |
| `src-tauri/src/bin/widget-statusline.rs`, `src-tauri/src/statusline.rs` | 상태줄 입력 처리와 기존 명령 전달, 기존 실행 형식 호환 |
| `src-tauri/src/claude_link.rs`, `src-tauri/src/lib.rs` | 설정 읽기, 연결·복원, 백업, 상태 판별 |
| `src-tauri/src/modes.rs` | 트레이·위젯 공통 메뉴, 체크와 안내 |
| `src-tauri/src/main.rs` | 설치 관리용 명령을 일반 앱 실행 전에 분기 |
| `scripts/build-installer.ps1`, `src-tauri/tauri.conf.json`, `src-tauri/installer/hooks.nsh`, `.gitignore` | 보조 프로그램 준비, NSIS 패키지, 업데이트와 제거 |
| `tests/installer.ps1`, `README.md`, `docs/claude-statusline.md`, `docs/windows-verification.md` | 설치 검증, 사용자 안내와 검증 결과 |

---

### Task 1: 기존 상태줄 명령 보존

**Files:** 수정 `src-tauri/src/statusline.rs`. 테스트는 `statusline.rs` 내부에 둔다.

**Interfaces:** 기존 `forward(cmd: &OsStr, args: &[OsString], input: &[u8], output: &mut impl Write) -> io::Result<i32>`을 유지한다. 새 연결의 명령 전달 함수는 Task 2에서 `widget-statusline.exe --managed`에 연결한다. 기존 인수 기반 호출도 계속 지원한다.

- [ ] `forward_quoted_command`에서 한글과 공백이 있는 임시 PowerShell 스크립트에 인용된 인수와 합성 JSON을 전달한다. 원래 명령만 실행한 경우와 표준 출력 바이트, 종료 코드가 같은지 확인한다.
- [ ] `managed_without_previous`에서 기존 명령 없이 사용률만 저장되고 표준 출력은 비어 있는지 확인한다. `legacy_forward`에서 현재 설치 방식의 실행 경로와 인수를 그대로 지원하는지 확인한다.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml statusline`을 실행해 새 동작의 실패를 확인한다.
- [ ] `forward_managed(command: Option<&str>, input: &[u8], output: &mut impl Write) -> io::Result<i32>`을 추가한다. 기존 명령은 토큰으로 재분할하지 않고 원래 Windows 셸의 명령 문자열을 유지한다. 새 명령을 조립할 때 계정 값이나 상태줄 입력을 섞지 않는다.
- [ ] 기존 인수 기반 호출은 그대로 둔다. 새 전달 함수는 기존 명령이 없을 때 출력 없이 0을 반환하며, 기존 명령이 있을 때 표준 입력을 전달하고 원래 종료 코드를 반환한다.
- [ ] 같은 테스트를 재실행한다. 기존 `preserve_statusline`까지 통과한 뒤 `feat: 기존 Claude 상태줄 명령 전달 방식 확장`으로 커밋한다.

### Task 2: 연결과 해제의 안전한 설정 변경

**Files:** 생성 `src-tauri/src/claude_link.rs`, 수정 `src-tauri/src/lib.rs`, `src-tauri/src/bin/widget-statusline.rs`. 테스트는 `claude_link.rs` 내부에 둔다.

**Interfaces:** `LinkState { Off, Managed, Legacy, Conflict }`, `LinkPaths { settings: PathBuf, helper: PathBuf, metadata: PathBuf }`, `inspect(paths: &LinkPaths) -> io::Result<LinkState>`, `set_enabled(paths: &LinkPaths, enabled: bool) -> io::Result<LinkState>`, `previous_command(paths: &LinkPaths) -> io::Result<Option<String>>`. 모든 파일 경로를 외부에서 전달할 수 있게 한다.

- [ ] `round_trip_empty`에서 설정 파일이 없는 경우 연결 후 해제하면 추가한 항목이 사라지고, 기존 상태줄이 있는 경우 원래 항목 전체가 복원되는지 확인한다.
- [ ] `preserve_other_edits`에서 연결 이후 다른 키를 수정한 뒤 해제해도 변경 내용이 유지되는지 확인한다. `manual_override`에서 사용자가 상태줄을 직접 바꿨으면 그 값을 보존하고 충돌로 보고한다.
- [ ] `reject_corrupt_or_changed`에서 잘못된 JSON, 저장 실패, 읽은 직후 다른 프로세스가 바꾼 설정에 대해 기존 내용이 보존되는지 확인한다. `repeat_toggle`에서 같은 요청을 두 번 보내도 중복 연결과 백업 덮어쓰기가 없는지 확인한다.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml claude_link`에서 실패를 확인한다.
- [ ] `LinkPaths::current() -> io::Result<LinkPaths>`는 `CLAUDE_CONFIG_DIR` 또는 `%USERPROFILE%\.claude` 아래의 `settings.json`만 선택한다. 보조 프로그램은 현재 실행 파일의 형제 경로로 찾고 연결 정보는 사용자 로컬 앱 데이터에 저장한다.
- [ ] `set_enabled`는 원본이 있으면 같은 사용자 폴더에 고유한 이름으로 백업하고, 기존 상태줄 항목과 앱이 등록할 명령을 기록한다. 보조 프로그램이 없거나 기존 상태줄 형식을 지원하지 못하면 원본을 수정하지 않는다.
- [ ] 설정 파일의 다른 키를 보존하고 변경 직전에 원본을 재확인한다. 같은 디렉터리 임시 파일로 교체하고 다시 읽어 검증한다. 실패 시 연결 정보를 정리하고, 원본이 바뀌었으면 덮어쓰지 않는다.
- [ ] 해제는 앱이 등록한 항목과 일치할 때만 기존 항목을 복원하거나 지운다. 사용자가 바꾼 상태줄은 그대로 둔다. 보조 프로그램에서 `--managed`를 먼저 구분하고 `previous_command`의 결과를 Task 1의 `forward_managed`에 전달한다. 상태줄 한도 저장 실패가 기존 명령 전달을 막지 않도록 한다.
- [ ] 양쪽 모듈 테스트를 통과시킨 뒤 `feat: Claude 상태줄 연결과 복원 관리`로 커밋한다.

### Task 3: 기존 사용자 연결과 메뉴

**Files:** 수정 `src-tauri/src/claude_link.rs`, `src-tauri/src/modes.rs`. 테스트는 두 모듈 내부에 둔다.

**Interfaces:** Task 2의 `inspect`, `set_enabled`, `LinkState`. `adopt_existing(paths: &LinkPaths) -> io::Result<LinkState>`는 이미 연동된 사용자에게만 적용한다. `sync_link_menu(app: &AppHandle)`은 실제 상태와 체크 표시를 맞춘다.

- [ ] `adopt_existing_once`에서 기존 `"C:/Apps/widget_ai/widget-statusline.exe" pwsh.exe -NoProfile -File "C:/Scripts/statusline.ps1"`을 두 번 읽어도 한 번만 연결된 상태로 인식하며 원본 JSON은 바뀌지 않는지 확인한다.
- [ ] `legacy_unlink`에서 기존 명령의 첫 실행 파일이 확인된 보조 프로그램인 경우에만 원래 명령을 복원한다. 이름만 비슷하거나 명령 중간에 문자열이 등장하는 경우에는 건드리지 않는다.
- [ ] `menu_failed_write`에서 연결 실패 후 체크가 꺼진 상태인지, `menu_refresh`에서 이미 연결된 설치는 첫 실행부터 체크가 켜지는지 확인한다.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml`에서 새 테스트의 실패를 확인한다.
- [ ] 기존 직접 호출을 `Legacy`로 식별한다. 첫 인수 뒤에 남은 원문을 그대로 사용한다. 경로가 바뀐 경우 이전 설치 정보로 확인된 연결만 새 경로로 갱신한다. 불명확하면 원래 설정을 보존하고 안내한다.
- [ ] 트레이와 위젯 우클릭 메뉴에 `Claude 실시간 연동` 체크 항목을 추가한다. 상태를 다시 읽어 성공 시에만 체크하고 실패하면 원상태로 맞춘다. 같은 동작이 중복 실행되지 않도록 한다.
- [ ] 연결 시 기존 상태줄이 유지됨을 안내하고, 적용이 늦으면 새 Claude 세션을 열도록 알린다. 연결 전후 모두 2분 조회가 동작하는지 확인한다.
- [ ] 전체 Rust 테스트를 통과시킨 뒤 `feat: 메뉴에서 Claude 실시간 연동을 켜고 끄기`로 커밋한다.

### Task 4: Windows 설치 파일과 업데이트

**Files:** 생성 `scripts/build-installer.ps1`, `tests/installer.ps1`. 수정 `src-tauri/tauri.conf.json`, `package.json`, `.gitignore`.

**Interfaces:** `npm run build:installer`는 Windows x64용 NSIS 설치 파일 하나를 생성한다. `tests/installer.ps1 -Mode Package`는 산출물과 번들 설정만 확인하고, `-Mode Install`은 격리된 테스트 계정에서 실행한다.

- [ ] `package_has_helper`에서 현재 설정으로 설치 파일이 없고 보조 프로그램도 포함되지 않는다는 실패를 확인한다. `fresh_install_unchanged`은 새 설치 직후 Claude 설정이 생성되지 않고 앱 폴더에 실행 파일 두 개가 있는지 검사한다.
- [ ] `same_path_upgrade`에서 기존 연결을 가진 테스트 계정을 업데이트한 뒤 `statusLine` 원문과 위치·표시 모드가 유지되는지 검사한다.
- [ ] `scripts/build-installer.ps1`에서 `cargo build --manifest-path src-tauri/Cargo.toml --release --bin widget-statusline`을 실행한다. Cargo 메타데이터로 실제 대상 폴더를 확인하고 보조 프로그램을 `src-tauri/binaries/widget-statusline-x86_64-pc-windows-msvc.exe`에 준비한다.
- [ ] `tauri.conf.json`의 `bundle.active`를 켜고 `targets`는 `nsis`, `windows.nsis.installMode`는 `currentUser`, `externalBin`은 `binaries/widget-statusline`으로 설정한다. 해당 임시 실행 파일을 Git에서 제외한다. [Tauri 외부 바이너리 규칙](https://v2.tauri.app/develop/sidecar/)을 따른다.
- [ ] `npm run build:installer`에서 준비와 Tauri 빌드가 순서대로 실행되고 한 단계라도 실패하면 중단되는지 확인한다. 기본 설치 경로와 기존 프로그램 종료 안내를 [NSIS 문서](https://v2.tauri.app/distribute/windows-installer/) 기준으로 검증한다.
- [ ] 격리된 Windows 계정에서 신규 설치와 동일 경로 업데이트를 시험한다. 설치된 보조 프로그램의 해시가 같은 빌드 산출물과 일치하고 기존 상태줄 출력이 유지되는지 확인한다. 실제 사용자의 실행 중인 위젯을 강제로 종료하지 않는다.
- [ ] 검증 후 `build: Windows 위젯과 상태줄 보조 프로그램을 함께 패키징`으로 커밋한다.

### Task 5: 제거 전 복원과 최종 검증

**Files:** 생성 `src-tauri/installer/hooks.nsh`. 수정 `src-tauri/src/main.rs`, `src-tauri/tauri.conf.json`, `tests/installer.ps1`, `README.md`, `docs/claude-statusline.md`, `docs/windows-verification.md`.

**Interfaces:** Task 2의 `set_enabled(paths, false)`와 Task 3의 기존 연결 판별을 재사용한다. `widget_ai.exe --prepare-uninstall`은 일반 위젯을 띄우지 않고 복원 완료 또는 연결 없음이면 0, 복원 실패 시 0 이외의 종료 코드를 반환한다.

- [ ] `block_uninstall_on_restore_failure`에서 쓰기가 거부된 설정으로 제거를 시도하면 보조 프로그램이 남고 재시도 안내가 표시되는지 확인한다.
- [ ] `uninstall_restores_only_link`에서 기존 상태줄이 복원되고 나중에 추가한 설정은 유지되는지 확인한다. `upgrade_keeps_link`에서 업데이트 시 제거용 복원이 실행되지 않는지 확인한다.
- [ ] `tests/installer.ps1 -Mode Uninstall`을 격리된 테스트 환경에서 실행해 기존 동작의 실패를 확인한다.
- [ ] `main.rs`에서 제거 준비 명령만 먼저 처리한다. 설정이 앱 소유인지 확인하고 연결이 없는 경우에는 파일을 만지지 않는다. 확인할 수 없는 연결은 삭제를 중단한다.
- [ ] NSIS의 `NSIS_HOOK_PREUNINSTALL`에서 실제 제거 전에 위 명령을 실행하고 종료 코드를 확인한다. 업데이트 경로와 일반 제거 경로를 구분한다. 실패하면 사용자에게 연동을 끈 뒤 재시도하도록 알리고 파일 삭제를 중단한다. [Tauri 설치 스크립트](https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi)의 실행 순서를 설치된 CLI 버전과 대조한다.
- [ ] `cargo fmt --manifest-path src-tauri/Cargo.toml --check`, `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`, `cargo test --manifest-path src-tauri/Cargo.toml`, `npx playwright test`, `npm run build:installer`를 실행해 모두 통과했는지 확인한다.
- [ ] 설치, 연결, 해제, 업데이트, 제거 순서로 실기 검증한다. 콘솔 창 노출, 상태줄 원문 출력, 명령 중복, 실제 설치 경로를 확인한다. 실행할 수 없었던 환경은 미검증으로 남긴다.
- [ ] 사용자 안내를 설치 파일과 메뉴 중심으로 갱신하고 실기 결과를 기록한다. 설치 파일, 테스트 JSON, 백업, 계정 정보가 커밋에 들어가지 않았는지 확인한다. `feat: 앱 제거 전 Claude 상태줄 복원과 설치 검증`으로 커밋한다.

## 완료 기준

새 사용자는 설치 파일 하나와 메뉴 한 번으로 연동할 수 있다. 기존 사용자에게 설정 변경을 요구하지 않는다. 업데이트와 제거 후에도 기존 Claude 상태줄이 동작한다. 실제 설치 시험이 끝나기 전에는 배포 완료로 표시하지 않는다.
