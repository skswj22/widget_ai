# Windows 시작 시 실행 구현 계획

> **작업하는 에이전트에게:** 필수 하위 스킬은 superpowers:executing-plans다. 작업을 순서대로 하고 단계마다 체크박스(`- [x]`)로 표시한다.

**목표:** 설정 화면의 스위치 하나로 Windows에 로그인할 때 위젯이 켜지게 한다.

**구조:** Rust 모듈 하나가 `Run` 레지스트리 값을 읽고 쓴다. 화면은 그 실제 상태를 받아 스위치로 보여 준다. 설치 훅은 이전 버전을 먼저 제거하는 설치에서 등록을 이어 준다.

**기술:** Rust, `windows` 0.62(`Win32_System_Registry` 이미 켜져 있음), Vite, Playwright, NSIS

**설계:** `docs/superpowers/specs/2026-12-30-autostart-design.md`

## 공통 조건

- 새 의존성을 넣지 않는다.
- 값 이름은 `widget_ai`다. Tauri 제거 프로그램이 이 이름을 지운다.
- 화면 문구는 `Windows 시작 시 실행`과 `로그인하면 위젯이 자동으로 켜집니다.` 그대로 쓴다.
- 자동 시험은 `HKCU\Software\` 아래 임시 키에서 하고 끝나면 지운다. 실제 `Run` 키는 읽지도 쓰지도 않는다.
- 커밋은 `type: 한국어 설명` 형식이고 트레일러를 넣지 않는다.

## 특히 살필 것

1. 작업 관리자에서 끈 항목: 스위치가 꺼짐으로 보이고, 켜면 다시 실행된다. → 작업 1
2. 공백과 한글이 있는 설치 경로: 정상으로 등록되고 켜짐으로 읽힌다. → 작업 1
3. 회사 정책 등으로 등록이 막힌 PC: 스위치가 실제 상태로 돌아간다. → 작업 2
4. 이전 버전을 먼저 제거하고 다른 폴더에 설치: 새 폴더 경로로 등록된다. → 작업 3
5. 꺼 둔 사람이 업데이트: 저절로 켜지지 않는다. → 작업 3

---

### Task 1: 등록 상태 읽고 쓰기

**파일:**
- 생성: `src-tauri/src/ui/autostart.rs`(시험 포함)
- 수정: `src-tauri/src/ui/mod.rs`, `src-tauri/src/ui/setup.rs`(`Picker`), `src-tauri/src/lib.rs`(명령 등록)

**주고받는 것:**
- `pub(super) fn enabled() -> bool`: 지금 실행 중인 파일의 등록 상태
- `#[tauri::command] pub fn set_autostart(enabled: bool) -> bool`: 바꾼 뒤 실제 상태를 돌려준다. 실패해도 오류 대신 실제 상태를 돌려준다.
- `Picker`에 `autostart: bool` 추가

내부 구조는 시험에서 키를 바꿀 수 있도록 아래와 같이 둔다.

```rust
struct Entry { run: HSTRING, approved: HSTRING, exe: PathBuf }
impl Entry {
    fn current() -> io::Result<Self>;                       // 실제 키와 current_exe()
    fn enabled(&self) -> bool;
    fn set(&self, on: bool) -> windows::core::Result<()>;   // 켤 때 approved 값도 지움
}
```

- [x] **1단계: 실패하는 시험 작성.** 임시 키 `Software\widget_ai-test-<pid>\Run`과 `...\Approved`를 쓰고, 끝나면 `RegDeleteTreeW`로 지운다.

`follows_windows`에서 확인할 것(실행 파일은 `C:\한글 폴더\Widget AI\widget_ai.exe`):

```rust
assert!(!entry.enabled());                    // 키가 없음
entry.set(false).unwrap();                    // 없는 값을 꺼도 오류가 아님
entry.set(true).unwrap();
assert_eq!(text(&entry.run), r#""C:\한글 폴더\Widget AI\widget_ai.exe""#);
assert!(entry.enabled());
write(&entry.run, r"c:\한글 폴더\widget ai\WIDGET_AI.EXE");   // 따옴표 없음, 대소문자 다름
assert!(entry.enabled());
for (first, on) in [(2, true), (3, false), (6, true), (7, false)] {
    mark(&entry.approved, first);             // 첫 바이트만 다른 12바이트
    assert_eq!(entry.enabled(), on);
}
entry.set(true).unwrap();                     // 작업 관리자의 꺼짐 표시도 지움
assert!(entry.enabled());
write(&entry.run, r#""C:\Other\widget_ai.exe""#);
assert!(!entry.enabled());
entry.set(true).unwrap();
assert!(entry.enabled());
entry.set(false).unwrap();
assert!(!entry.enabled());
```

- [x] **2단계: 실패 확인.** `cargo test --manifest-path src-tauri/Cargo.toml --release --lib follows_windows` → 실패(`Entry` 구현 없음)
- [x] **3단계: 구현.** `RegGetValueW`, `RegSetKeyValueW`, `RegDeleteKeyValueW`를 쓴다. 지울 때 `ERROR_FILE_NOT_FOUND`와 `ERROR_PATH_NOT_FOUND`는 성공으로 본다.
- [x] **4단계: 통과 확인.** 같은 명령 → 1개 통과
- [x] **5단계: 커밋.** `feat: Windows 시작 항목 등록과 해제 추가`

### Task 2: 설정 화면 스위치

**파일:**
- 수정: `src/settings.js`, `src/main.js`
- 시험: `tests/widget.spec.js`

**주고받는 것:**
- 받음: `picker.autostart`, `invoke('set_autostart', { enabled }) -> boolean`
- 만듦: `renderSettings`의 동작 목록에 `setAutostart(enabled) -> Promise<boolean>`

- [x] **1단계: 실패하는 시험 작성.** 가짜 `picker`에 `autostart`를 넣고, `set_autostart`는 `set_fast`처럼 답을 기다리게 한다.
  - `autostart_switch`: `autostart: true`로 열면 켜짐이고 설명은 `로그인하면 위젯이 자동으로 켜집니다.`다. 누르면 답이 올 때까지 비활성이고 `{ enabled: false }`를 한 번만 보낸다. `answer(false)` 뒤에는 꺼짐이다. 드래그로 바꾼 도구 순서는 그대로다.
  - `autostart_shows_real_state`: 꺼짐에서 눌렀는데 `answer(false)`가 오거나 `refuse('failed')`가 오면 꺼짐으로 돌아가고 다시 누를 수 있다.
  - `autostart_works_on_first_run`: 최초 실행에서도 활성 상태다.
- [x] **2단계: 실패 확인.** `npx playwright test -g autostart --timeout=5000` → 3개 실패
- [x] **3단계: 구현.** 빠른 조회 스위치를 만드는 코드를 `renderSettings` 안의 함수 하나로 묶어 두 스위치가 같이 쓴다. 새 스위치는 빠른 조회 바로 아래에 둔다. CSS는 바꾸지 않는다.
- [x] **4단계: 통과 확인.** `npx playwright test` → 34개 통과. 설정 화면을 라이트와 다크로 찍어 두 카드의 높이와 간격, 스위치 위치가 같은지 본다.
- [x] **5단계: 커밋.** `feat: 설정에 Windows 시작 시 실행 스위치 추가`

### Task 3: 이전 버전을 먼저 제거하는 설치

**파일:**
- 수정: `src-tauri/installer/hooks.nsh`
- 시험: `tests/hooks.nsi`, `tests/installer.ps1`(`Hooks`)

**동작:** 이미 쓰고 있는 `WidgetDefaultDirectory`(창을 띄울 때, 제거 화면보다 먼저 실행)에서 `Run` 값을 변수에 읽어 둔다. `NSIS_HOOK_POSTINSTALL`에서 변수가 비어 있지 않으면 `"$INSTDIR\${MAINBINARYNAME}.exe"`를 따옴표째 쓴다. 키 경로는 `WIDGET_RUN_KEY`로 정의하고 `!ifndef`로 감싸 시험에서 바꿀 수 있게 한다.

**주의:** 실제 `installer.nsi`는 `hooks.nsh`를 불러온 뒤에 `PRODUCTNAME`과 `MAINBINARYNAME`을 정의한다. 훅의 `Function`은 불러오는 순간 컴파일되므로 그 안에서 두 이름을 쓰면 글자 그대로 남는다. 함수에서는 값 이름을 `"widget_ai"`로 직접 적는다. 나중에 펼쳐지는 매크로에서는 두 이름을 써도 된다.

- [x] **1단계: 시험 순서를 실제와 맞추기.** `tests/hooks.nsi`에서 `!include "${HOOKS}"`를 `PRODUCTNAME`과 `MAINBINARYNAME` 정의보다 앞에 둔다. 함수에서 두 이름을 쓰는 실수를 시험이 잡게 된다.
- [x] **2단계: 실패하는 시험 작성.** 모의 설치 프로그램에 `/REPLACE` 옵션을 넣는다. `WidgetDefaultDirectory`를 부른 뒤 `Run` 값을 지워 이전 제거 프로그램을 흉내 낸다. `tests/installer.ps1`은 `makensis`에 `/DWIDGET_RUN_KEY=Software\widget_ai-hooks-<guid>`를 넘기고, 그 키를 `finally`에서 지운다.
  - `replace_keeps_autostart`: `"C:\Old\app.exe"`가 등록된 상태에서 `/S /REPLACE /D=<app>` → 값이 `"<app>\app.exe"`
  - `replace_keeps_autostart_off`: 값이 없는 상태에서 같은 설치 → 값이 없음
  - `silent_update_leaves_autostart`: `"C:\Old\app.exe"`가 등록된 상태에서 `/REPLACE` 없이 `/S /D=<app>` → 값이 그대로임
- [x] **3단계: 실패 확인.** `pwsh -NoProfile -File tests/installer.ps1 -Mode Hooks` → `replace_keeps_autostart 실패`
- [x] **4단계: 구현**
- [x] **5단계: 통과 확인.** 같은 명령 → 모두 통과
- [x] **6단계: 커밋.** `feat: 이전 버전을 제거하고 설치해도 자동 실행 유지`

### Task 4: 문서, 버전, 실제 확인

**파일:**
- 수정: `README.md`(자동 실행, 직접 업데이트), `docs/windows-verification.md`(시험 수와 확인 내용), `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`(1.9.0)

- [x] **1단계:** README의 시작 폴더 안내를 스위치 안내로 바꾸고, 전에 넣은 바로가기는 지우라고 적는다. 직접 업데이트 줄에 자동 실행도 유지된다고 적는다.
- [x] **2단계:** 버전을 1.9.0으로 올리고 전체 검사(fmt, clippy, cargo test, Playwright, Hooks, 설치 파일 빌드, Staged)를 통과시킨다.
- [x] **3단계:** Windows Sandbox에서 만든 설치 파일로 확인한다. 이 PC의 설치와 레지스트리는 건드리지 않는다.
  - 설치하고 실제 스위치를 눌러 `Run` 값이 생기는지
  - 등록된 명령을 그대로 실행하면 위젯이 켜지는지
  - Sandbox 안에서 다시 시작한 뒤 위젯이 저절로 켜지는지. 다시 시작이 되지 않으면 이 항목은 확인하지 못했다고 문서와 보고에 적는다.
  - `/S /NS /R`로 다시 설치해도 값이 남는지
  - 실제 설치 파일로 이전 버전을 먼저 제거하고 설치해도 값이 남는지. 모의 설치 프로그램으로는 실제 순서를 다 확인할 수 없다.
  - 제거하면 값이 사라지는지
- [x] **4단계: 커밋.** `docs: 자동 실행 안내를 설정 스위치로 변경`, `chore: 버전을 1.9.0으로 올림`
