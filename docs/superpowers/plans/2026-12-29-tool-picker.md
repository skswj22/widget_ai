# 사용할 도구와 순서 고르기 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 처음 실행할 때와 우클릭 메뉴의 "설정..."에서 쓰는 도구를 고르고 순서를 정하면, 카드와 작업표시줄이 그대로 따른다.

**Architecture:** 선택은 `modes.json`에 저장하고 `RefreshState`가 메모리에 들고 있다. 화면으로 보내는 `Snapshot`에는 고른 도구만 정한 순서로 담으므로 카드와 작업표시줄은 받은 순서대로 그리기만 한다. 설정 화면은 기존 `widget`, `popup` 웹뷰 안에서 전환한다.

**Tech Stack:** Rust, Tauri 2, Win32(GDI), JavaScript, Playwright. 새 의존성은 없다.

**Spec:** [설계](../specs/2026-12-29-tool-picker-design.md)

## Global Constraints

- 새 의존성을 추가하지 않는다. 끌기는 포인터 이벤트로 직접 만든다.
- 1.0.0의 `modes.json`(`desktop`, `taskbar`, `position`)을 그대로 읽는다. `tools`가 없으면 기존 사용자다.
- 최초 실행에서 완료를 누르기 전에는 파일을 저장하지 않고, 조회하지 않고, 작업표시줄 위젯을 숨긴다.
- 화면 문구: 제목 `사용할 도구`, 안내 `쓰는 도구를 고르고, 끌어서 순서를 정하세요.` / `위의 두 개가 작업표시줄에 나옵니다.`, 버튼 `완료`, 표시 `설치되지 않음`, `작업표시줄 1번째 줄`, `작업표시줄 2번째 줄`, 메뉴 `설정...`.
- 작업표시줄 이름은 `Codex`, `Claude`, `agy`이고 빈 둘째 줄은 `-`이다.
- 테스트는 임시 폴더와 합성 데이터로 한다. 실제 사용자 설정과 설치본을 테스트에 쓰지 않는다.
- 기존 미커밋 파일 `2026-12-29-account-reset-design.md`는 건드리지 않는다. 커밋은 `type: 한국어 설명`이며 트레일러를 넣지 않는다.

## Review Focus

- 최초 실행 중 창을 옮기거나 메뉴를 눌렀다가 종료함: 다음 실행에서 다시 물어야 한다. (작업 1)
- 조회 중인 도구를 끔: 늦게 온 결과가 카드로 되살아나지 않아야 한다. (작업 2)
- `modes.json`의 `tools`가 비었거나 중복됨: 빈 화면이 아니라 쓸 수 있는 상태로 시작한다. (작업 1)
- 설정을 보는 동안 1분마다 다시 그리거나 사용량이 갱신됨: 고르던 순서가 사라지지 않아야 한다. (작업 3)
- 줄을 끄는 도중 창 밖에서 놓음: 줄이 떠 있는 채로 남지 않아야 한다. (작업 3)

---

### Task 1: 실행 파일 찾기와 선택 저장

**Files:**
- Modify: `src-tauri/src/usage/model.rs`, `src-tauri/src/usage/providers/mod.rs`, `src-tauri/src/ui/modes.rs`

**Interfaces:**
- Produces: `Tool::ALL: [Tool; 3]`(Codex, Claude, Agy), `Tool::program(self) -> &'static str`(`codex`, `claude`, `agy`), `Tool`의 `Deserialize`.
- Produces: `providers::find_program(name: &str, path: &OsStr) -> Option<PathBuf>`. PATH 폴더 순서로 보고 한 폴더에서는 `.exe`를 `.cmd`보다 먼저 고른다. `providers::installed(tool: Tool) -> bool`.
- Produces: `Modes.tools: Option<Vec<Tool>>`. `None`은 최초 실행이다. `Modes`는 더 이상 `Copy`가 아니다. `fn load(path: &Path, limits: &Path) -> Modes`.

- [x] **Step 1: 실패하는 테스트 작성**

```rust
// providers/mod.rs
fn finds_exe_before_cmd() {
    // 임시 폴더 a에는 codex.cmd와 확장자 없는 codex, b에는 codex.exe와 codex.cmd
    assert_eq!(find_program("codex", &join([&a])), Some(a.join("codex.cmd")));
    assert_eq!(find_program("codex", &join([&b, &a])), Some(b.join("codex.exe")));
    assert_eq!(find_program("agy", &join([&a, &b])), None);
}
fn runs_cmd_program() {
    // echo.cmd: "@echo off\r\necho {\"ok\":1}"
    assert_eq!(run(&dir.join("echo.cmd"), &[], None).unwrap().trim(), r#"{"ok":1}"#);
}
// ui/modes.rs
fn tools_survive_restart() {
    // 둘 다 없음 → None, 1.0.0의 modes.json → 세 도구, claude-limits.json만 있음 → 세 도구
    // tools: [claude, codex] → 그대로, [] → 세 도구, [claude, claude] → [claude]
}
fn first_run_is_not_saved() {
    // Current { modes: tools None, position Some } → needs_save() == false
    // tools Some → true
}
```

- [x] **Step 2: 실패 확인.** `cargo test --lib providers:: ui::modes` → 함수가 없어 컴파일 실패.
- [x] **Step 3: 구현.** `query`는 `find_program(program, PATH)`의 전체 경로를 `run(program: &Path, args, input) -> Option<String>`에 넘긴다. 이름만으로는 npm이 만든 `codex.cmd`를 실행하지 못한다. `Shared::flush`는 `Current::needs_save()`가 참일 때만 쓴다.
- [x] **Step 4: 통과 확인.** 같은 명령 PASS.
- [x] **Step 5: 커밋 둘.** `fix: npm으로 설치한 도구도 실행`, `feat: 고른 도구와 순서를 설정에 저장`.

### Task 2: 고른 도구만 조회하고 순서대로 내보내기

**Files:**
- Modify: `src-tauri/src/usage/refresh.rs`, `src-tauri/src/ui/taskbar.rs`, `README.md`

**Interfaces:**
- Consumes: `Tool::ALL`, `Modes.tools`.
- Produces: `RefreshState::select(&mut self, tools: Vec<Tool>)`(뺀 도구의 값과 계정을 비우고 `revision`을 올림), `RefreshState::view(&self) -> Snapshot`(고른 도구만 정한 순서로), `refresh::choose(app: &AppHandle, tools: Vec<Tool>)`(select, publish, 새로 고른 도구의 스레드 깨우기).
- Produces: 작업표시줄의 `Mini.data: [Option<(Tool, Option<f64>)>; 2]`, `fn row(data: Option<(Tool, Option<f64>)>) -> (&'static str, String)`.

- [x] **Step 1: 실패하는 테스트 작성**

```rust
// refresh.rs
fn view_follows_selection() {
    // Codex 34, Claude 10 적용 후 select([Agy, Codex])
    // view().readings의 tool == [Agy, Codex], 뺀 Claude를 다시 고르면 five == None
    // revision은 select마다 증가
}
fn unselected_result_is_dropped() {
    state.select(vec![Tool::Codex]);
    assert!(!state.apply(9, reading(Tool::Claude, 20.)));
}
// taskbar.rs
fn rows_follow_order() {
    // readings [Agy 3.6] → [("agy", "4%"), ("-", "")]
    // readings [Claude 99.5, Codex 없음] → [("Claude", "100%"), ("Codex", "—")]
}
```

- [x] **Step 2: 실패 확인.** `cargo test --lib refresh taskbar` → 컴파일 실패.
- [x] **Step 3: 구현.** 조회 스레드는 고르지 않은 동안 `std::thread::park()`로 쉬고, 쉬는 시간은 `park_timeout`으로 기다린다. `snapshot` 명령과 `publish`는 `view()`를 쓴다. `draw`의 `trunc`를 없애고, 왼쪽 여백 4는 표시할 두 줄 중 `Claude`가 `100%`일 때 쓴다. README의 "이 위젯에서는 소수점을 빼고 표시합니다."를 지운다. 반올림은 "숫자를 읽는 법"에서 이미 설명한다.
- [x] **Step 4: 통과 확인.** 같은 명령 PASS.
- [x] **Step 5: 커밋 둘.** `feat: 고른 도구만 조회하고 정한 순서로 표시`, `fix: 작업표시줄 사용률도 반올림해 표시`.

### Task 3: 설정 화면

**Files:**
- Create: `src/settings.js`
- Modify: `src/view.js`(`tools`, `element`, `logo` 내보내기), `src/main.js`, `src/widget.css`
- Test: `tests/widget.spec.js`

**Interfaces:**
- Consumes: 명령 `picker` → `{ first: boolean, tools: [{ tool, selected, installed }] }`, 명령 `choose_tools({ tools: string[] })`, 이벤트 `open-settings`(작업 4에서 제공).
- Produces: `renderSettings(root, items, done)`. `done(tools: string[])`은 고른 도구를 화면 순서대로 받는다.

- [x] **Step 1: 실패하는 테스트 작성** (`tests/widget.spec.js`, 가짜 `invoke`가 `picker`에 답하게 확장)

```js
test('first_run_picks_tools')   // first: true → .tool 3줄, 카드 0개, Esc로 닫히지 않음, 설치 안 된 줄은 체크 해제 + '설치되지 않음'
                                // 완료 → choose_tools { tools: ['claude', 'agy'] }
test('drag_reorders_not_window')// agy 줄을 위로 끌면 순서가 바뀌고 start_dragging 호출 없음, 제목을 끌면 호출됨
test('drag_ends_outside')       // 끌다가 창 밖에서 놓으면 .drag 없음, transform 비어 있음
test('arrow_keys_reorder')      // ArrowUp 뒤 순서 변경, 포커스 유지
test('hidden_popup_skips_first_run') // label이 popup이면 first: true여도 카드 화면으로 시작
test('needs_one_tool')          // 모두 해제 → 완료 disabled, 둘 고르면 '작업표시줄 1번째 줄', '작업표시줄 2번째 줄'
test('settings_survive_updates')// open-settings로 연 뒤 usage-changed가 와도 고르던 순서 유지, Esc → 카드로, choose_tools 호출 없음
```

- [x] **Step 2: 실패 확인.** `npx playwright test` → 새 테스트 7개 FAIL, 기존 4개 PASS.
- [x] **Step 3: 구현.** 모양은 설계의 시안을 따른다. 끌기는 줄에 `setPointerCapture`를 걸고 줄 높이의 절반을 넘으면 이웃과 자리를 바꾼다. `enableDrag`는 `.tool`에서 시작한 누르기를 무시한다. `redraw`는 설정 화면이 열려 있으면 높이만 맞춘다. `popup-closed`는 설정도 닫는다. 시작할 때 `picker`를 불러 최초 실행 화면을 여는 것은 `widget` 창만 한다. 숨은 `popup`까지 열면 완료 뒤에도 설정 화면에 머문다.
- [x] **Step 4: 통과 확인.** 11개 PASS.
- [x] **Step 5: 커밋.** `feat: 사용할 도구와 순서를 고르는 설정 화면 추가`.

### Task 4: 최초 실행, 메뉴, 명령 연결

**Files:**
- Create: `src-tauri/src/ui/setup.rs`
- Modify: `src-tauri/src/ui/mod.rs`, `src-tauri/src/ui/modes.rs`, `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: 작업 1~3의 이름 그대로.
- Produces: `fn choices(saved: Option<&[Tool]>, installed: impl Fn(Tool) -> bool) -> Vec<Choice>`, `enum Place { Widget, Popup }`, `fn settings_place(desktop: bool, popup: bool) -> Place`, 명령 `picker`, `choose_tools`.

- [x] **Step 1: 실패하는 테스트 작성**

```rust
fn choices_order() {
    // 최초 실행, Claude와 agy만 설치 → Claude 선택, agy 선택, Codex 미선택·설치 안 됨 순
    // saved [Agy] → agy 선택, Codex 미선택, Claude 미선택 순
}
fn settings_open_where_visible() {
    // popup 보임 → Popup, 바탕화면만 보임 → Widget, 둘 다 없음 → Popup
}
fn chosen_tools_are_checked() {
    // clean(vec![]) == None, clean([Claude, Claude]) == Some([Claude])
}
```

- [x] **Step 2: 실패 확인.** `cargo test --lib setup` → 컴파일 실패.
- [x] **Step 3: 구현.** 메뉴는 구분선 아래에 `설정...`, `종료` 순으로 둔다. `apply`는 `tools`가 `None`이면 작업표시줄 위젯을 숨긴다. `anchor_popup`은 작업표시줄 위치를 모르면 `restore_position(None, ...)`으로 화면 오른쪽 아래에 둔다. 최초 실행이면 `RefreshState`를 빈 선택으로 시작한다.
- [x] **Step 4: 전체 검사.** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npx playwright test`, `tests/installer.ps1 -Mode Hooks`, `npm run build:installer`, `-Mode Staged` 모두 통과.
- [x] **Step 5: 커밋.** `feat: 최초 실행과 우클릭 메뉴에서 도구 설정 열기`.

### Task 5: 실제 화면 검증

**Files:**
- Modify: `docs/windows-verification.md`

- [x] **Step 1:** Windows Sandbox에 새로 설치해 확인한다. 최초 실행 화면이 나오고 작업표시줄 위젯은 없다. 완료 전 종료하면 다시 묻는다. 가짜 `claude.exe`, `agy.exe`를 PATH에 두면 둘만 체크된다. 끌어서 순서를 바꾸고 완료하면 카드와 작업표시줄이 그 순서로 나온다. 우클릭 메뉴의 설정으로 다시 바꾼다. 연동과 제거까지 기존 항목도 다시 통과한다.
- [x] **Step 2:** Sandbox에서 1.0.0을 설치해 `modes.json`을 만든 뒤 새 파일로 업데이트하면 묻지 않고 세 도구가 나온다.
- [x] **Step 3:** 결과를 기록하고 커밋한다. `docs: 도구 고르기 실제 화면 검증 기록`.
