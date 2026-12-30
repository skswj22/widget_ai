# 확인 시각과 경고 색 구현 계획

> **작업하는 에이전트에게:** 필수 하위 스킬은 superpowers:executing-plans다. 작업을 순서대로 하고 단계마다 체크박스(`- [ ]`)로 표시한다.

**목표:** 값이 언제 확인됐는지와 조회 실패를 보여 주고, 80%와 90%를 넘은 사용률을 색으로 알린다.

**구조:** 조회 결과(`Reading`)에 마지막 확인 시각과 실패 여부를 넣어 화면으로 보낸다. 문구는 화면이 고른다. 색은 화면(CSS)과 작업표시줄(GDI)에서 각각 칠한다.

**기술:** Rust, `windows` 0.62, Vite, Playwright

**설계:** `docs/superpowers/specs/2026-12-30-freshness-warning-design.md`

## 공통 조건

- 새 의존성을 넣지 않는다.
- 문구는 `확인 중`, `방금 확인`, `N분 전 확인`, `조회 실패 · N분 전 값`, `조회 실패`, `N분 전 값`이다. 단위는 분, 시간, 일이다.
- 색은 주황 `#FFB347`(다크), `#A94C00`(라이트), 빨강 `#FF626E`(다크), `#C9163C`(라이트)다. 80 초과와 90 초과를 반올림 전 값으로 판단한다.
- 실제 `claude-limits.json`과 Claude 설정을 바꾸는 시험은 하지 않는다. 조회 간격과 5분 뒤 재시도는 그대로 둔다.
- 커밋은 `type: 한국어 설명` 형식이고 트레일러를 넣지 않는다.

## 특히 살필 것

1. 쉬고 있는 Claude 세션이 옛 값을 되풀이함: 새로 확인한 것처럼 보이지 않는다. → 작업 1
2. agy가 오류 JSON으로 답함: 마지막 값이 남고 실패로 본다. → 작업 1, 2
3. 실패하는 동안 초기화 시각이 지나 값이 모두 비워짐: `조회 실패`만 보인다. → 작업 3
4. 계정을 바꾼 직후: 옛 계정의 값과 확인 시각이 남지 않는다. → 작업 2
5. 125%처럼 딱 떨어지지 않는 배율: 작업표시줄 글자의 위치가 1.9.0과 같다. → 작업 4

---

### Task 1: 도구별 성공과 실패 구별

**파일:** `src-tauri/src/usage/model.rs`, `src-tauri/src/usage/providers/{mod,agy,claude}.rs`, `src-tauri/src/claude/statusline.rs`(시험은 각 파일 안)

**주고받는 것:**
- `Reading`에 `checked_at: Option<i64>`, `failed: bool` 추가. `Reading::empty`는 `None`, `false`
- `agy::limits(data, now) -> Option<Windows>`: 한도를 하나라도 읽었을 때만 `Some`
- `claude::refresh(path) -> bool`: 이번에 한도를 읽어 저장했으면 `true`. 5분 대기 중이면 `false`
- `statusline::read_since(path, now, after) -> Option<Observed>`: 만료된 한도는 비워서 돌려준다. `Observed`와 필드 `at`, `five`, `week`는 `pub(crate)`
- `collect_with_identity`: `failed`는 계정이나 한도를 읽지 못한 것이다. `checked_at`은 Codex와 agy가 성공했을 때 조회가 끝난 시각, Claude는 저장 파일의 `at`이다.

- [ ] **1단계: 실패하는 시험 작성.**

```rust
// statusline.rs: repeated_value_keeps_time
store(&path, 1, limit(40., 1000), None).unwrap();
save_limits(&path, input(40, 1000).as_bytes(), 5).unwrap();
assert_eq!(read_since(&path, 5, 0).unwrap().at, 1);
save_limits(&path, input(41, 1000).as_bytes(), 6).unwrap();
assert_eq!(read_since(&path, 6, 0).unwrap().at, 6);
// providers/mod.rs: agy_gemini_only를 고침
let (five, week) = agy::limits(&data, 10).unwrap();
assert!(agy::limits(&serde_json::Value::Null, 10).is_none());
assert!(agy::limits(&json!({"command":{"data":{"groups":[{"name":"Gemini Models","buckets":[]}]}}}), 10).is_none());
```

- [ ] **2단계: 실패 확인.** `cargo test --manifest-path src-tauri/Cargo.toml --release --lib` → 컴파일 실패(`Option`이 아님). 나머지를 고친 뒤 `repeated_value_keeps_time`이 `at` 5로 실패하는지 본다.
- [ ] **3단계: 구현.** `save_limits`는 합친 값이 기존 값과 같으면 파일을 쓰지 않는다. `/usage`가 부르는 `store`는 항상 쓴다.
- [ ] **4단계: 통과 확인.** 같은 명령 → 모두 통과
- [ ] **5단계: 커밋.** `feat: 도구별 한도 조회 성공 여부와 확인 시각 추가`

### Task 2: 마지막 값과 확인 시각 유지

**파일:** `src-tauri/src/usage/refresh.rs`(시험 포함)

**주고받는 것:**
- 받는 것: 작업 1의 `Reading`, `Observed`
- `RefreshState::settle(&mut self, reading: &mut Reading, account: Option<u64>)`: Codex가 아닌 도구의 계정 확인과 값 유지. 지금 작업 스레드 안에 있는 `change_account` 부분을 옮긴 것이다.

| 상황 | 값 | `checked_at` | `failed` |
| --- | --- | --- | --- |
| 계정을 못 읽음 | 비움 | 비움 | `true` |
| 계정이 바뀜 | 비움 | 비움 | `false` |
| 같은 계정, agy 실패 | 이전 값 | 이전 값 | `true` |
| 같은 계정, Codex 실패 | 이전 값 | 이전 값(세션 기록으로 앞당겨질 수 있음) | `true` |

- [ ] **1단계: 실패하는 시험 작성.** `agy_failure_keeps_last`, `account_change_clears_checked`, `codex_failure_keeps_checked`에서 위 표의 네 줄을 확인한다. `live_order_partial_and_recovery`에는 세션 기록 시각(밀리초)이 `checked_at`(초)에 반영되고, 시각이 뒤로 가지 않는지를 더한다.
- [ ] **2단계: 실패 확인.** `cargo test ... --lib refresh` → 새 시험이 실패
- [ ] **3단계: 구현.**
  - `finish_codex`: 같은 계정이면 `checked_at`은 새 값과 이전 값 중 늦은 쪽이다. 값이 같으면 알리지 않던 부분은 지운다. 확인 시각이 매분 바뀌고, 남겨 두면 실패 중에 세션 기록으로 확인한 시각이 화면에 가지 않는다.
  - `merge_live`: 받아들인 기록은 사용률이 그대로여도 `checked_at`을 올린다. 그것만 바뀌었을 때는 지금처럼 `false`를 돌려준다(매분 조회 때 화면에 간다).
  - 1초 루프와 계정이 바뀐 뒤의 Claude: `claude_limits`가 `Observed`를 돌려주게 하고 `checked_at`도 함께 넣는다.
- [ ] **4단계: 통과 확인.** 전체 cargo 시험 통과
- [ ] **5단계: 커밋.** `feat: 조회 실패 시 마지막 값과 확인 시각 유지`

### Task 3: 화면 문구와 경고 색

**파일:** `src/view.js`, `src/widget.css`, 시험 `tests/widget.spec.js`

**주고받는 것:** 받는 것은 `reading.checked_at`(초 또는 `null`), `reading.failed`

- [ ] **1단계: 실패하는 시험 작성.**
  - `checked_line`: 상세 화면 마지막 요소 `.checked`의 글자. 값이 있고 실패가 아닐 때 `checked_at`이 `null`, 59초, 60초, 7200초, 86400초 전이면 `확인 중`, `방금 확인`, `1분 전 확인`, `2시간 전 확인`, `1일 전 확인`. 실패이고 180초, 480초 전이면 `3분 전 확인`, `조회 실패 · 8분 전 값`. 실패이고 두 한도가 모두 `null`이면 `checked_at`과 관계없이 `조회 실패`.
  - `card_shows_failure`: 정상일 때 `.card small span`이 없다. 실패 480초 전이면 `8분 전 값`, 값이 없으면 `조회 실패`이고 카드의 `aria-label`은 `Codex 상세 보기, 8분 전 값`처럼 끝난다. 카드 높이는 정상일 때와 같고, 문구의 왼쪽은 `5H` 글자의 왼쪽과 같다. 너비 454와 360에서 넘치거나 줄이 바뀌지 않는다.
  - `warning_colors`: 사용률 80, 80.4, 90, 90.1, `null`의 색과 밑줄을 두 테마에서 확인한다. 80과 `null`은 기존 색에 밑줄 없음, 80.4와 90은 주황 점선, 90.1은 빨강 실선. 상세 화면의 숫자도 같다. 막대의 `--accent`와 숫자의 폭은 그대로다.
  - `themes_readable`의 자료에 85와 95, 실패한 도구를 넣어 대비 4.5:1을 함께 확인한다.
- [ ] **2단계: 실패 확인.** `npx playwright test --timeout=5000 -g "checked_line|card_shows_failure|warning_colors"` → 3개 실패
- [ ] **3단계: 구현.** `percentage(limit)`이 `b`에 클래스 `high` 또는 `full`을 붙인다. 색은 `--high`, `--full` 변수로 둔다. 밑줄은 `text-decoration`과 `text-underline-offset: 2px`를 쓴다.
- [ ] **4단계: 통과 확인.** `npx playwright test` 전체 통과
- [ ] **5단계: 커밋.** `feat: 마지막 확인 시각과 사용률 경고 색 표시`

### Task 4: 작업표시줄 경고 색

**파일:** `src-tauri/src/ui/taskbar.rs`, `src-tauri/src/ui/placement.rs`(시험은 각 파일 안)

**주고받는 것:**
- `fn warning(used: Option<f64>, light: bool) -> Option<(u32, bool)>`: `0xAARRGGBB` 색과 실선 여부
- `fn paint(width, height, dpi, data: Rows, light: bool, show: impl FnOnce(HDC, &[u32]))`: `draw`에서 그리는 부분을 떼어 낸 것. `draw`는 `show`에서 `UpdateLayeredWindow`를 부르고, 시험은 픽셀을 본다.

모양(기준선은 그 줄 글자의 baseline, 단위는 96dpi 기준 px):

| 부분 | 위치 |
| --- | --- |
| 배경 | 숫자 폭의 좌우 2px, 기준선 위 11px부터 아래 4px까지. 다크 `#151515`, 라이트 `#FFFFFF`, 불투명 |
| 밑줄 | 숫자 폭, 기준선 아래 2px에서 두께 1px. 주황은 1px씩 번갈아 긋는다 |

- [ ] **1단계: 실패하는 시험 작성.**
  - `placement.rs`: 창의 왼쪽은 `tray + scale(6) - scale(70)`으로 1.9.0과 같고 오른쪽은 `tray + scale(6) + scale(2)`다. 기존 시험의 기대값을 이에 맞춘다.
  - `warning_levels`: 80, 80.4, 90, 90.1, 없음을 두 밝기에서 확인한다.
  - `warning_paint`: dpi 96, 120, 144, 192에서 `Claude 100%`와 `Codex 85%`를 그린다. 배경의 네 모서리가 불투명한 배경색이고, 배경이 다른 줄로 넘어가지 않고, 밑줄이 빨강은 이어지고 주황은 끊긴다. `Codex 50%`인 줄에는 불투명한 배경이 없다. 알파가 0인 픽셀은 없다.
- [ ] **2단계: 실패 확인.** `cargo test ... --lib ui` → 새 시험 실패
- [ ] **3단계: 구현.** 글자는 지금처럼 흰색으로 그린 뒤, 경고 배경 안의 픽셀만 글자가 덮은 정도로 배경색과 경고색을 섞는다. 글자의 오른쪽 끝은 `width - scale(2)`다.
- [ ] **4단계: 통과 확인.** 전체 cargo 시험 통과
- [ ] **5단계: 커밋.** `feat: 작업표시줄 위젯에 사용률 경고 색 적용`

### Task 5: 1.10.0 정리와 실제 확인

**파일:** 버전 5곳(`package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`), `README.md`, `docs/windows-verification.md`, 설계 문서의 상태

- [ ] **1단계:** 버전을 1.10.0으로 올리고, README의 지표 해석에 확인 시각, 조회 실패, 경고 색을 개조식으로 적는다. 설계 문서 링크를 더한다.
- [ ] **2단계:** fmt, clippy, cargo, Playwright, 설치 훅, 설치 파일 검사와 빌드를 모두 통과시킨다.
- [ ] **3단계:** 설치된 앱과 분리한 환경에서 빌드한 앱을 켜서 카드, 상세 화면, 작업표시줄을 다크와 라이트로 찍는다. 사용률과 실패는 가짜 도구로 만든다. `Claude 100%`에서 배경과 글자가 겹치는지 본다.
- [ ] **4단계:** 시험 수와 확인한 내용을 `docs/windows-verification.md`에 적는다.
- [ ] **5단계: 커밋.** `chore: 1.10.0 준비`
