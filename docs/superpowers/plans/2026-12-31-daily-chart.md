# 7일 막대그래프 구현 계획

> **작업하는 에이전트에게:** 필수 하위 스킬은 superpowers:executing-plans다. 작업을 순서대로 하고 단계마다 체크박스(`- [ ]`)로 표시한다.

**목표:** 상세 화면의 주간 토큰 아래에 최근 7일의 하루 토큰을 막대로 보여 준다.

**구조:** 토큰 집계가 합계 두 개 대신 7일 값을 돌려준다. 화면은 이 값에서 오늘과 주간을 구하고 막대를 그린다.

**기술:** Rust, Tauri 2, Vite, Playwright

**설계:** `docs/superpowers/specs/2026-12-31-daily-chart-design.md`

## 공통 조건

- 새 의존성, 새 색, 새 설정을 넣지 않는다.
- 숫자는 `Intl.NumberFormat('ko-KR', { notation: 'compact' })`로 줄인다.
- 사용자에게 보이는 새 글자는 `일`~`토`와 이미 쓰는 `오늘`뿐이다.
- 커밋은 `type: 한국어 설명` 형식이고 트레일러를 넣지 않는다.

## 특히 살필 것

1. 앱을 켜 둔 채 날이 바뀜: 파일이 그대로여도 막대가 한 칸씩 옮겨 간다. → 작업 1
2. 모두 0인 주: 0으로 나누지 않는다. → 작업 2
3. 하루만 매우 많이 쓴 주: 적게 쓴 날도 0과 구별된다. → 작업 2
4. 폭 360px에서 모든 날이 네 자리 `만`인 경우: 숫자가 겹치거나 화면이 넘치지 않는다. → 작업 2
5. Codex의 막대는 흰색이나 검은색이다: 테마를 바꾸면 막대도 바뀐다. → 작업 2

---

### Task 1: 7일 값 돌려주기

**파일:** `src-tauri/src/usage/tokens.rs`(시험은 파일 안), `src-tauri/src/usage/model.rs`

**주고받는 것:**
- `Daily`를 지운다. `Reading.tokens: Option<[u64; 7]>`. 0번이 6일 전, 6번이 오늘이다.
- `TokenIndex::read(&mut self, tool: Tool, root: &Path, now: DateTime<Local>) -> Option<[u64; 7]>`

- [ ] **1단계: 시험 수정.** 있는 시험의 기대값을 7일 값으로 바꾼다.

```rust
// codex_today_and_last_seven_days: 22일 40, 23일 누적 100, 29일 누적 135
Some([60, 0, 0, 0, 0, 0, 35])      // 29일
Some([0, 0, 0, 0, 0, 35, 0])       // 파일은 그대로, 30일
// 오늘보다 뒤의 날짜는 세지 않는다: 같은 파일을 새 TokenIndex로 28일에 읽음
Some([40, 60, 0, 0, 0, 0, 0])
// claude_duplicate_and_cache
Some([0, 0, 0, 0, 0, 0, 14])
// agy_calls_by_local_day
Some([322, 0, 0, 0, 0, 0, 647])
// 나머지 시험의 `.today`는 `[6]`
```

- [ ] **2단계: 실패 확인.** `cargo test --manifest-path src-tauri/Cargo.toml --release --lib tokens` → 타입이 맞지 않아 컴파일 실패. 0만 돌려주는 구현을 넣고 단언에서 실패하는지 본다.
- [ ] **3단계: 구현.** `first`부터 며칠째인지로 칸을 고른다. 범위를 벗어난 날짜는 버린다.
- [ ] **4단계: 통과 확인.** 같은 명령 → 모두 통과. Task 2를 마칠 때까지 화면이 맞지 않으므로 커밋은 Task 2에서 함께 한다.

### Task 2: 막대 그리기

**파일:** `src/view.js`, `src/widget.css`, 시험 `tests/widget.spec.js`

**주고받는 것:**
- 받는 것: `reading.tokens`는 숫자 7개의 배열이거나 `null`
- 만드는 것: `.tokens` 안의 `ol.days > li` 7개. `li`의 `title`은 전체 숫자이고, 안에는 요일, 줄인 숫자, 막대(`div`, 0이면 없음)가 있다.

- [ ] **1단계: 실패하는 시험 작성.** 시험 자료의 `tokens`를 배열로 바꾼다. 오늘과 주간 줄의 기대값은 그대로 둔다. 시간대는 `Asia/Seoul`로 고정한다(시험 시각은 12월 29일 화요일).
  - `daily_chart`: `tokens: [9200000, 21400000, 0, 1, 31200000, 23660000, 8640000]`
    - 요일이 `수, 목, 금, 토, 일, 월, 오늘`이다.
    - 숫자가 `920만, 2140만, 0, 1, 3120만, 2366만, 864만`이고 `title`은 `9,200,000`처럼 전체 숫자다.
    - 막대 높이(px): 가장 큰 날 54, 0인 날은 막대 없음, 1인 날 2, 나머지는 비율대로(±0.5)다.
    - 막대 아래쪽이 모두 같은 높이다. 막대 색은 다크 `rgb(255, 255, 255)`, 라이트 `rgb(28, 28, 30)`이고 Claude는 `rgb(217, 119, 87)`이다.
  - `daily_chart_edges`: 모두 0이면 `0` 7개와 막대 0개다. `null`이면 `.days`가 없고 두 줄 모두 `—`다. 폭 454와 360에서 모든 날이 `99,994,999`일 때 이웃한 숫자가 겹치지 않고, 줄이 바뀌지 않으며, 화면이 옆으로 넘치지 않는다.
  - `themes_readable`: 상세 화면에 막대가 있는 채로 대비를 본다(자료가 배열로 바뀌어 저절로 포함됨). 막대 7개가 있는지 단언을 하나 더한다.
- [ ] **2단계: 실패 확인.** `npx playwright test --timeout=5000 -g "daily_chart|detail_and_back|themes_readable"` → 새 시험과 자료를 바꾼 시험 실패
- [ ] **3단계: 구현.** 토큰 칸에도 `--accent`를 넣는다. 날짜는 `render`가 받은 시각에서 `setDate`로 하루씩 뺀다. 요일을 먼저 읽도록 DOM에서는 요일을 앞에 두고 `order`로 아래에 놓는다. 숫자는 `white-space: nowrap`이다.
- [ ] **4단계: 통과 확인.** `npx playwright test` 전체 통과
- [ ] **5단계: 커밋.** `feat: 상세 화면에 최근 7일 토큰 막대그래프 추가`(Task 1 포함)

### Task 3: 1.12.0 정리와 실제 확인

**파일:** 버전 5곳(`package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`), `README.md`, `docs/screenshot.png`, `docs/windows-verification.md`, 설계 문서의 상태

- [ ] **1단계:** 버전을 1.12.0으로 올린다. README의 상세 화면 설명에 막대를 더하고, 설계와 코드 서명 조사 문서 링크를 더한다. 화면 예시를 다시 찍는다.
- [ ] **2단계:** fmt, clippy, cargo, Playwright, 설치 훅, 설치 파일 검사와 빌드를 모두 통과시킨다.
- [ ] **3단계:** 설치된 앱과 분리한 환경에서 빌드한 앱을 켜고, 날짜를 나눠 만든 기록 파일로 확인한다.
  - 세 도구의 막대, 오늘, 주간이 파일에 적은 값과 같다.
  - 창을 화면 오른쪽 아래에 붙이고 상세 화면을 열고 닫아도 화면 밖으로 나가지 않는다.
  - 다크와 라이트로 찍어 정렬과 겹침을 본다.
- [ ] **4단계:** 시험 수와 확인한 내용을 `docs/windows-verification.md`에 적는다.
- [ ] **5단계: 커밋.** `chore: 1.12.0 준비`
