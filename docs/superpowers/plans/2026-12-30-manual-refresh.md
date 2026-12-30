# 수동 새로고침 구현 계획

> **작업하는 에이전트에게:** 필수 하위 스킬은 superpowers:executing-plans다. 작업을 순서대로 하고 단계마다 체크박스(`- [ ]`)로 표시한다.

**목표:** 카드 위 아이콘 줄의 버튼으로 표시한 도구를 바로 다시 조회한다.

**구조:** 도구마다 돌고 있는 조회 스레드를 깨우는 명령 `refresh`를 더한다. 명령은 깨우거나 이미 돌던 조회가 끝나면 답한다. 화면은 답이 올 때까지 아이콘을 돌린다.

**기술:** Rust, Tauri 2, Vite, Playwright

**설계:** `docs/superpowers/specs/2026-12-30-manual-refresh-design.md`

## 공통 조건

- 새 의존성을 넣지 않는다.
- 이름은 `새로고침`, 조회하는 동안 `새로고침 중`이다. 아이콘은 `src/logos/refresh.svg`를 쓴다.
- 조회를 시작한 지 15초가 안 된 도구는 다시 묻지 않는다. 실패해서 쉬는 Claude는 실패한 지 60초부터 다시 묻는다.
- 자동 조회 간격(60초)과 Claude의 실패 후 대기(300초)는 그대로 둔다.
- 실제 Claude 서버에 자주 묻는 시험은 하지 않는다. 시험은 가짜 프로그램으로 한다.
- 커밋은 `type: 한국어 설명` 형식이고 트레일러를 넣지 않는다.

## 특히 살필 것

1. 조회하는 중에 누름: 같은 도구를 연달아 두 번 조회하지 않는다. → 작업 1
2. 기다리는 도구를 설정에서 뺌: 아이콘이 계속 돌지 않는다. → 작업 1
3. 빠른 도구가 먼저 끝나 카드가 다시 그려짐: 아이콘이 계속 돌고 키보드 초점이 남는다. → 작업 2
4. `/usage`가 사용량을 쓴 뒤 영구히 멈춘 상태: 버튼을 눌러도 묻지 않는다. → 작업 1
5. 쉬던 Claude가 방금 계정만 확인하고 넘어감: 그 회차가 15초 안이어도, 쉬는 것이 풀렸으면 다시 조회한다. → 작업 1

---

### Task 1: 조회를 바로 시작하는 명령

**파일:** `src-tauri/src/usage/refresh.rs`, `src-tauri/src/usage/providers/{mod,claude}.rs`, `src-tauri/src/lib.rs`(시험은 각 파일 안)

**주고받는 것:**
- `claude::pause(next: i64, now: i64) -> Pause`: `None`(쉬지 않음), `Ended`(실패한 지 60초가 지나 끝내도 됨), `Holding`(더 쉬어야 함)
- `claude::end_pause() -> Pause`: `Ended`이면 `NEXT`를 0으로 바꾼다. `providers`에서 `Pause`와 함께 내보낸다.
- `RefreshState.rounds: [Round; 3]`, `Round { started: Option<Instant>, running: bool, done: u64 }`
- `RefreshState::ask(&mut self, now: Instant, claude: Pause) -> Vec<(Tool, u64)>`: 필요한 스레드를 깨우고, 기다릴 도구와 그 도구가 도달할 `done` 값을 돌려준다.
- `RefreshState::waiting(&self, waits: &[(Tool, u64)]) -> bool`: 선택된 도구 가운데 아직 끝나지 않은 것이 있는지
- 명령 `refresh`: `#[tauri::command(async)]`. `ask`한 뒤 `waiting`이 `false`가 될 때까지 0.1초마다 본다.

- [ ] **1단계: 실패하는 시험 작성.**

```rust
// claude.rs: retry_after_failure (실패 시각 1000, NEXT 1300)
assert_eq!(pause(1300, 1059), Pause::Holding);
assert_eq!(pause(1300, 1060), Pause::Ended);
assert_eq!(pause(1300, 1300), Pause::None);
assert_eq!(pause(0, 1060), Pause::None);
assert_eq!(pause(i64::MAX, 1060), Pause::Holding);

// refresh.rs: refresh_asks_idle_tools (workers에는 현재 스레드를 넣는다)
// 모두 쉬는 중이고 시작한 지 15초 → 세 도구 모두 (tool, done + 1), running = true
// 바로 다시 ask → 같은 목록, 이미 조회하는 중이라 park 토큰을 새로 남기지 않는다
// Codex만 끝나고 14초 → Codex가 목록에 없다
// Claude가 끝나고 14초, Pause::Ended → Claude가 목록에 있다
// Claude가 끝나고 15초, Pause::Holding → Claude가 목록에 없다
// 선택하지 않은 도구 → 목록에 없다

// refresh.rs: refresh_ends
// 목록의 도구가 모두 done에 도달하면 waiting = false
// 끝나지 않은 도구를 select로 빼면 waiting = false
// 그 뒤 새로 시작한 조회는 앞의 목록에 영향을 주지 않는다
```

- [ ] **2단계: 실패 확인.** `cargo test --manifest-path src-tauri/Cargo.toml --release --lib` → 함수가 없어 컴파일 실패. 빈 구현을 넣고 시험이 단언에서 실패하는지 본다.
- [ ] **3단계: 구현.** 스레드는 회차를 시작할 때 `started`와 `running`을, 회차가 끝나면 `apply` 결과와 관계없이 `running`과 `done`을 바꾼다. `ask`가 깨울 때 `running`을 먼저 켜므로, 스레드가 깨기 전에 다시 눌러도 두 번 깨우지 않는다.
- [ ] **4단계: 통과 확인.** 같은 명령 → 모두 통과
- [ ] **5단계: 커밋.** `feat: 표시한 도구를 바로 조회하는 명령 추가`

### Task 2: 새로고침 버튼

**파일:** `src/view.js`, `src/main.js`, `src/widget.css`, 시험 `tests/widget.spec.js`

**주고받는 것:**
- 받는 것: 명령 `refresh`(인자 없음, 모두 끝나면 답함)
- `render`의 `menu`에 `busy` 추가: 0이면 쉬는 중, 아니면 돌기 시작한 시각(ms)

- [ ] **1단계: 실패하는 시험 작성.** 가짜 `invoke`는 `refresh`에 `window.answer`를 부를 때까지 답하지 않는다.
  - `bar_replaces_menu_in_*`: 이름 순서가 `바탕화면 위젯, 작업표시줄 위젯, 새로고침, (항상 위), 설정, 종료`다. `새로고침`은 `menu`가 아닌 `refresh`를 부른다.
  - `refresh_button`: 누르면 이름이 `새로고침 중`이 되고 `animation-name`이 `spin`이다. 다시 눌러도 `refresh`는 한 번만 불린다. `usage-changed`로 카드가 바뀐 뒤에도 이름, 회전, 초점이 그대로다. 상세 화면에 다녀와도 같다. 답하면 `새로고침`으로 돌아가고, 다시 누르면 두 번째 `refresh`가 불린다.
  - `refresh_recovers`: `window.refuse`로 실패해도 `새로고침`으로 돌아간다.
  - `refresh_reduced_motion`: `reducedMotion: 'reduce'`이면 `animation-name`이 `none`이고 `opacity`가 0.3이다. 마우스를 올려도 같다.
  - `bar_icons_line_up`은 그대로 통과해야 한다.
- [ ] **2단계: 실패 확인.** `npx playwright test --timeout=5000 -g "bar_replaces|refresh_"` → 5개 실패
- [ ] **3단계: 구현.** `main.js`가 `busy`를 들고 그릴 때마다 넘긴다. 아이콘은 0.8초에 한 바퀴 돌고, `animation-delay`를 `busy - 지금`으로 두어 다시 그려도 각도가 이어진다. 답이 오면 돌던 바퀴를 마저 돌고 멈춘다.
- [ ] **4단계: 통과 확인.** `npx playwright test` 전체 통과
- [ ] **5단계: 커밋.** `feat: 새로고침 버튼 추가`

### Task 3: 1.11.0 정리와 실제 확인

**파일:** 버전 5곳(`package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`), `README.md`, `docs/screenshot.png`, `docs/windows-verification.md`, 설계 문서의 상태

- [ ] **1단계:** 버전을 1.11.0으로 올리고, README의 사용법에 버튼과 두 가지 제한을 개조식으로 적는다. 설계 문서 링크를 더하고 화면 예시를 다시 찍는다.
- [ ] **2단계:** fmt, clippy, cargo, Playwright, 설치 훅, 설치 파일 검사와 빌드를 모두 통과시킨다.
- [ ] **3단계:** 설치된 앱과 분리한 환경에서 빌드한 앱을 켜고 가짜 도구의 호출 기록으로 확인한다.
  - 자동 조회 20초 뒤에 누르면 세 도구를 모두 한 번씩 조회하고 카드가 새 값으로 바뀐다.
  - 바로 다시 누르면 조회가 늘지 않는다.
  - Claude가 실패하고 1분이 지나기 전에 누르면 `/usage`를 부르지 않고, 지난 뒤에 누르면 바로 부른다.
  - 다크와 라이트로 아이콘 줄을 찍어 굵기와 정렬을 본다.
- [ ] **4단계:** 시험 수와 확인한 내용을 `docs/windows-verification.md`에 적는다.
- [ ] **5단계: 커밋.** `chore: 1.11.0 준비`
