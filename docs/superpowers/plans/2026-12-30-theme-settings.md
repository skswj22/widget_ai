# 테마, 설정으로 옮긴 Claude 연동, 숨은 위젯 고치기 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 라이트·다크 테마를 고를 수 있고, Claude 실시간 연동을 설정 화면에서 켜고 끄며, 위젯이 모두 숨어 다시 켤 수 없는 일이 없게 한다.

**Architecture:** 테마와 표시 상태는 기존 `Modes`(`modes.json`)에 둔다. 화면 색은 CSS 변수로 모으고 `<html data-theme>`에 따라 라이트 값으로 바꾼다. 중복 실행은 이름 있는 Windows 이벤트 하나로 막고, 같은 이벤트로 기존 위젯에 "앞으로 나오라"고 알린다.

**Tech Stack:** Rust, Tauri 2, Win32, CSS 변수, Playwright. 새 의존성은 없고 `windows` 크레이트에 `Win32_Security`, `Win32_System_Threading` 기능만 추가한다.

**Spec:** `docs/superpowers/specs/2026-12-30-theme-settings-design.md`

## Global Constraints

- 기본 테마는 다크다. 1.2.2의 `modes.json`을 그대로 읽고 저장된 위치, 도구, 순서를 바꾸지 않는다.
- 라이트에서 Codex와 GitHub 로고만 반전한다. Claude와 Antigravity 로고, 작업표시줄 위젯은 그대로 둔다.
- 아이콘은 모두 `src/logos/*.svg` 파일로 두고 `import`와 `<img>`로 불러온다.
- 앱 문구는 하십시오체다. 새 문구는 설계 문서의 "바뀌는 문구" 두 개뿐이다.
- 세로 정렬은 1px 단위로 맞추고 소수점은 버린다.
- 커밋은 `type: 한국어 설명`, 트레일러 없음, 한 커밋에 한 목적. 이메일과 사용 기록을 넣지 않는다.
- 실제 Claude 설정(`~/.claude/settings.json`)을 바꾸는 시험은 Windows Sandbox에서만 한다.

## Review Focus

- 최초 실행에서 도구를 고르기 전에 바탕화면 위젯을 끔: 작업표시줄 위젯은 아직 숨어 있으므로 꺼지면 안 된다. (작업 2)
- 연동 스위치를 빠르게 두 번 누름: 처리 중에는 다시 눌리지 않고, 끝나면 실제 상태를 보여야 한다. (작업 5)
- 도구 순서를 바꾸던 중 테마나 연동을 누름: 고르던 도구와 순서가 유지되어야 한다. (작업 4, 5)
- 첫 화면이 뜨기 전에 사용량 갱신이 먼저 도착함: 다크로 잠깐 그려지면 안 된다. (작업 4)
- 두 번째 실행이 첫 번째가 준비되기 전에 일어남: 신호가 사라지지 않고 준비된 뒤 위젯이 나와야 한다. (작업 3)

---

### Task 1: 올리지 않은 1.2.3 변경 정리

**Files:** 작업 트리의 미커밋 변경 14개

- [x] **Step 1:** 버전 파일 5개(`package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`)를 1.3.0으로 바꾼다.
- [x] **Step 2:** `npx playwright test` → 14개 통과. `cargo test --manifest-path src-tauri/Cargo.toml` → 76개 통과.
- [x] **Step 3: 커밋 세 개.**
  - `style: Antigravity 로고를 가벼운 벡터로 교체` (`src/logos/agy.svg`)
  - `feat: 설정 화면에 GitHub 저장소 링크 추가` (버전 파일을 뺀 나머지)
  - `chore: 버전을 1.3.0으로 올림` (버전 파일 5개)

### Task 2: 마지막 위젯은 끌 수 없게

**Files:**
- Modify: `src-tauri/src/ui/modes.rs`(`Modes`, `load`, `change`)
- Test: 같은 파일의 `mod tests`

**Interfaces:**
- Produces: `impl Modes { fn shown(&self) -> bool; fn edit(&mut self, edit: impl FnOnce(&mut Modes)) }`. `shown`은 `desktop || (taskbar && tools.is_some())`다. `edit`은 결과가 `shown`이 아니면 바꾸기 전 값으로 되돌린다.

- [x] **Step 1: 실패하는 테스트 작성.**

```rust
fn last_widget_stays()     // tools Some: taskbar를 끈 뒤 desktop을 끄면 desktop은 true 그대로
                           // desktop을 끈 뒤 taskbar를 끄면 taskbar는 true 그대로
                           // 둘 다 켜진 상태에서는 하나씩 꺼진다
fn first_run_keeps_desktop() // tools None, taskbar true: desktop을 꺼도 true 그대로
fn hidden_modes_open_desktop() // {"desktop":false,"taskbar":false,"position":[1,2],"tools":["agy"]} →
                           // desktop true, taskbar false, position (1,2), tools [Agy]
```

- [x] **Step 2: 실패 확인.** `cargo test --manifest-path src-tauri/Cargo.toml ui::modes` → `shown`, `edit`이 없어 컴파일 실패.
- [x] **Step 3: 구현.** `change`가 `Modes::edit`을 부른다. 메뉴 두 항목과 Alt+F4(`CloseRequested`)가 모두 `change`를 지나므로 다른 곳은 고치지 않는다. 메뉴의 체크 표시는 이어서 부르는 `apply`가 실제 값으로 되돌린다. `load`는 읽은 값의 `desktop`과 `taskbar`가 모두 `false`이면 `desktop`을 `true`로 바꾼다.
- [x] **Step 4: 통과 확인.** 같은 명령 PASS.
- [x] **Step 5: 커밋.** `fix: 두 위젯이 모두 꺼져 다시 켤 수 없는 문제 수정`

### Task 3: 다시 실행하면 기존 위젯 보여 주기

**Files:**
- Create: `src-tauri/src/ui/instance.rs`
- Modify: `src-tauri/src/ui/mod.rs`, `src-tauri/src/ui/modes.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`

**Interfaces:**
- Consumes: `modes.rs`의 `activate`, `show_popup`
- Produces:
  - `instance::Instance`: 이벤트 핸들을 가진 구조체
  - `instance::claim(name: &str) -> Option<Instance>`: 먼저 실행된 것이 없으면 `Some`. 있으면 신호를 보내고 `None`
  - `Instance::on_repeat(self, show: impl Fn() + Send + 'static)`: 스레드에서 신호를 기다리다 올 때마다 `show`를 부름
  - `modes::show(app: &AppHandle)`: `desktop`이 켜져 있으면 바탕화면 위젯을 `activate`, 꺼져 있으면 `show_popup`

- [x] **Step 1: 실패하는 테스트 작성.** 이름에 프로세스 번호를 붙여 설치된 위젯과 섞이지 않게 한다.

```rust
fn second_claim_signals_first() // first = claim(name) → Some. 두 번째 claim(name) → None을 on_repeat보다 먼저 부름
                                // 그 뒤 first.on_repeat(..)을 걸어도 1초 안에 신호를 한 번 받는다
                                // 세 번째 claim(name) → None, 신호를 한 번 더 받는다
```

- [x] **Step 2: 실패 확인.** `cargo test --manifest-path src-tauri/Cargo.toml ui::instance` → 컴파일 실패.
- [x] **Step 3: 구현.** `CreateEventW`(자동 재설정, 처음엔 꺼짐)로 이벤트를 만들고 바로 `GetLastError`가 `ERROR_ALREADY_EXISTS`인지 본다. 이미 있으면 `AllowSetForegroundWindow(ASFW_ANY)`를 먼저 부르고 `SetEvent`를 부른다. 이벤트를 만들지 못하면 막지 않고 그대로 실행한다. `lib.rs`의 `run`은 맨 처음에 `claim("Local\\com.skswj22.widgetai")`를 부르고 `None`이면 돌아간다. `setup`의 끝에서 `on_repeat`을 걸고, `show`는 `run_on_main_thread`로 부른다. 설치와 제거 옵션은 `main.rs`에서 `run` 전에 처리되므로 영향이 없다.
- [x] **Step 4: 통과 확인.** 전체 `cargo test`, `cargo clippy --all-targets -- -D warnings` PASS.
- [x] **Step 5: 커밋.** `feat: 이미 켜져 있을 때 다시 실행하면 기존 위젯 표시`

### Task 4: 라이트·다크 테마

**Files:**
- Create: `src/logos/sun.svg`, `src/logos/moon.svg`(흰 선, 24×24)
- Modify: `src-tauri/src/ui/modes.rs`, `src-tauri/src/ui/setup.rs`, `src-tauri/src/lib.rs`, `src/main.js`, `src/settings.js`, `src/view.js`, `src/widget.css`
- Test: `modes.rs`의 `mod tests`, `tests/widget.spec.js`

**Interfaces:**
- Produces(Rust): `enum Theme { Dark, Light }`(serde 소문자, 기본 `Dark`), `Modes.theme: Theme`, `Picker.theme: Theme`, 명령 `set_theme(app, theme: Theme)`. 값을 저장하고 모든 창에 `theme-changed`(값은 `"dark"` 또는 `"light"`)를 보낸다. `change`를 거치지 않아 창 위치와 팝업을 건드리지 않는다.
- Produces(JS): `settings.js`의 `applyTheme(theme)`는 `document.documentElement.dataset.theme`과 `.theme button`의 `aria-pressed`를 바꾼다. `renderSettings(root, picker, { done, openRepo, setTheme })`로 시그니처를 바꾼다. `picker`는 `{ first, tools, theme }`이다.

- [x] **Step 1: 실패하는 테스트 작성.**

```rust
fn theme_survives_restart() // {"tools":["agy"]} → Dark. Light로 저장하고 다시 읽으면 Light
                            // modes_survive_restart의 값에도 theme: Theme::Light를 넣는다
```

```js
// open()에 theme 인자를 추가해 picker가 돌려준다
test('theme_applies_everywhere')   // light로 시작: html[data-theme=light]. '다크 모드'를 누르면 set_theme { theme: 'dark' } 호출
                                   // emit('theme-changed', 'dark') 뒤 data-theme=dark, 다크 버튼 aria-pressed=true, 라이트는 false
                                   // 누르기 전에 바꾼 도구 순서가 그대로다. 팝업 창도 emit을 받으면 바뀐다
test('theme_before_first_paint')   // picker 응답을 늦추고 그 사이 usage-changed를 보내도 .card가 0개이고 main이 보이지 않는다
test('light_logos')                // 라이트에서 Codex와 .repo 로고만 filter가 invert(1), Claude와 Antigravity는 none
                                   // Codex 카드 막대의 --accent가 라이트에서 글자색, 다크에서 흰색
test('themes_readable')            // 두 테마의 평소, 상세, 설정 화면에서 보이는 모든 글자와 바탕의 명암비가 4.5 이상
                                   // 고르지 않은 도구(.off)는 일부러 흐리게 하므로 3 이상. 장식인 .grip과 누를 수 없는 버튼은 뺀다
test('empty_window_keeps_size')    // 최초 실행의 팝업처럼 readings가 []이면 usage-changed를 받아도 set_size를 부르지 않는다
```

- [x] **Step 2: 실패 확인.** `cargo test ... ui::modes`는 컴파일 실패, `npx playwright test -g "theme|light"`는 실패.
- [x] **Step 3: 구현.**
  - 색: `widget.css`의 색을 아래 변수로 모은다. 사용하는 곳의 다크 값은 지금과 같아야 한다. `color-scheme`도 테마를 따른다.

| 변수 | 다크 | 라이트 |
| --- | --- | --- |
| `--page` 창 바탕 | `#000` | `#f2f2f7` |
| `--card` 카드 | `#151515` | `#fff` |
| `--hover` | `#202020` | `#f7f7fa` |
| `--chip` 요금제, 테마 버튼 바탕, 끄는 줄 | `#262626` | `#e3e3e8` |
| `--text` | `#fff` | `#1c1c1e` |
| `--dim` 보조 글자 | `#b5b5b5` | `#636369` |
| `--track` 막대 빈칸, 꺼진 스위치 | `#363636` | `#dcdce1` |
| `--green` | `#8ee6c0` | `#17835c` |
| `--on-green` | `#000` | `#fff` |

  - `#d4d4d4`, `#ccc`, `#bbb`는 다크에서 지금 값을 유지하고 라이트에서는 `--dim`과 같은 값을 쓴다. `view.js`의 Codex 강조색은 `var(--text)`로 바꾼다.
  - 첫 화면: `main:empty { display: none }`을 넣는다. `main.js`의 `start`는 `theme-changed`를 듣기 시작한 뒤 `picker`를 받아 `applyTheme`을 부르고, 그다음에 나머지 이벤트를 듣고 `snapshot`을 그린다. 팝업도 `picker`를 받지만 `first`는 지금처럼 무시한다. 빈 화면은 높이가 0이므로 `redraw`는 높이가 0이면 창 크기를 바꾸지 않는다.
  - 고르지 않은 도구의 흐림은 다크에서 지금 값(`opacity: .55`)을 유지하고 라이트에서는 `.75`로 한다.
  - 설정 화면: `footer`를 `grid-template-columns: 1fr auto 1fr`로 바꾸고 가운데에 해와 달 버튼을 둔다. 이름은 `aria-label="라이트 모드"`, `"다크 모드"`다. 누르면 `setTheme`만 부르고, 표시는 `theme-changed`를 받아 바꾼다. 고르지 않은 아이콘은 흐리게 하고, 라이트에서는 아이콘을 반전한다.
- [x] **Step 4: 통과 확인.** `npx playwright test`, `cargo test`, `cargo clippy --all-targets -- -D warnings` 모두 PASS. `settings_line_up`에 `.theme img`와 `.done`의 비교를 더해 0px인지 본다.
- [x] **Step 5: 두 테마의 세 화면을 캡처해 설계 시안과 비교한다.**
- [x] **Step 6: 커밋.** `feat: 라이트 테마 추가`

### Task 5: Claude 실시간 연동을 설정으로

**Files:**
- Modify: `src-tauri/src/ui/modes.rs`, `src-tauri/src/ui/setup.rs`, `src-tauri/src/lib.rs`, `src-tauri/installer/hooks.nsh:47`, `src/main.js`, `src/settings.js`, `src/widget.css`
- Test: `tests/widget.spec.js`

**Interfaces:**
- Consumes: `renderSettings(root, picker, actions)`(작업 4)
- Produces: `Picker.linked: bool`, 명령 `set_link(enabled: bool) -> bool`(비동기, 처리 뒤 실제 연결 상태를 돌려줌), `actions.setLink(enabled) -> Promise<boolean>`

- [x] **Step 1: 실패하는 테스트 작성.** 스위치는 `role="switch"`인 체크박스이고 이름은 `Claude 실시간 연동`이다.

```js
test('link_switch')             // linked: true → 켜져 있음. 누르면 set_link { enabled: false } 한 번, 응답 전에는 disabled
                                // 응답이 false면 꺼짐. 응답 전 다시 눌러도 호출은 한 번
                                // 누르기 전에 바꾼 도구 체크와 순서가 그대로다
test('link_switch_reverts')     // linked: false에서 켰는데 응답이 false → 다시 꺼짐, 누를 수 있음
test('link_waits_for_first_run')// first: true → 스위치 disabled
```

- [x] **Step 2: 실패 확인.** `npx playwright test -g link_` → 실패.
- [x] **Step 3: 구현.**
  - `toggle_link`를 `set_link`로 바꾼다. `adopt_existing` 뒤 `Conflict`가 아니면 `link::set_enabled(&paths, enabled)`를 부르고, 끝나면 `inspect`로 읽은 실제 상태를 돌려준다. 성공하면 알림창을 띄우지 않는다. 실패하거나 겹치면 별도 스레드에서 알림창을 띄워, 창을 닫기 전에도 스위치가 되돌아가게 한다.
  - 문구 두 개를 설계 문서대로 바꾼다. 성공 문구 두 개는 지운다.
  - 우클릭 메뉴에서 `claude-link` 항목, `Controls.claude`, `sync_link_menu`를 지운다. 시작할 때 부르는 `link::adopt_existing`은 예전 연결을 이어받으므로 남긴다.
  - 스위치는 도구 목록 아래 한 줄(`.link`)에 둔다. 켜짐은 `--green`, 꺼짐은 `--track`이다. `settings_line_up`에 `.link .name`과 `.link`, 스위치와 `.link`의 비교를 더한다.
- [x] **Step 4: 통과 확인.** `npx playwright test`, `cargo test`, `cargo clippy --all-targets -- -D warnings` 모두 PASS.
- [x] **Step 5: 커밋.** `feat: Claude 실시간 연동을 설정 화면으로 이동`

### Task 6: 문서와 실제 화면 검증

**Files:**
- Modify: `README.md`, `docs/claude-statusline.md`, `docs/windows-verification.md`, `docs/superpowers/specs/2026-12-30-theme-settings-design.md`(상태 줄)

- [x] **Step 1:** 우클릭 메뉴로 연동을 켠다는 설명을 설정 화면 기준으로 고친다. 테마 고르기, 마지막 위젯은 끌 수 없다는 점, 다시 실행하면 기존 위젯이 나온다는 점을 README에 더한다. `modes.json` 설명에 테마를 더한다.
- [x] **Step 2:** 전체 검사 7종(fmt, clippy, test, playwright, hooks, installer, staged)을 돌린다. 모두 0.
- [x] **Step 3:** Windows Sandbox에서 1.2.2를 설치하고 `modes.json`의 두 표시를 모두 `false`로 바꾼 뒤 1.3.0으로 업데이트해 아래를 확인한다.
  - 바탕화면 위젯이 보이고 다크이며 위치, 도구, 순서가 그대로다.
  - 설정에서 라이트를 누르면 위젯과 팝업이 바뀌고, 종료 후 다시 켜도 라이트다.
  - 연동 스위치를 켜고 끄면 `settings.json`의 상태줄이 등록되고 원래대로 돌아온다. 다른 방식으로 연결된 설정에서는 스위치가 되돌아가고 알림창이 뜬다.
  - 우클릭 메뉴에 연동 항목이 없고, 마지막 하나는 메뉴와 Alt+F4로 꺼지지 않는다.
  - 두 번 실행해도 프로세스는 하나다. 다른 창에 가려진 위젯이 앞으로 나오고, 바탕화면 위젯을 끈 상태에서는 팝업이 열린다.
  - 설치와 제거 시험이 다시 통과한다.
- [x] **Step 4:** 검증 기록을 고치고 커밋한다. `docs: 테마와 설정 변경 설명과 검증 기록`
