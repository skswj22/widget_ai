#[cfg(test)]
use crate::usage::model::Limit;
use crate::usage::{
    model::{Reading, Tool},
    providers,
    tokens::TokenIndex,
};
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    thread::Thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize, Clone)]
pub struct Snapshot {
    pub revision: u64,
    pub readings: Vec<Reading>,
}

fn index(tool: Tool) -> usize {
    match tool {
        Tool::Codex => 0,
        Tool::Claude => 1,
        Tool::Agy => 2,
    }
}

pub struct RefreshState {
    // Always holds every tool. `view` picks the chosen ones.
    snapshot: Snapshot,
    tools: Vec<Tool>,
    workers: Vec<(Tool, Thread)>,
    generations: [u64; 3],
    accounts: [Option<u64>; 3],
    changed_at: [i64; 3],
    live: LiveOrder,
}

#[derive(Default)]
struct LiveOrder {
    started: i64,
    seen: [i64; 2],
}

impl Default for RefreshState {
    fn default() -> Self {
        Self {
            snapshot: Snapshot {
                revision: 0,
                readings: Tool::ALL.map(Reading::empty).to_vec(),
            },
            tools: Tool::ALL.to_vec(),
            workers: Vec::new(),
            generations: [0; 3],
            accounts: [None; 3],
            changed_at: [0; 3],
            live: LiveOrder::default(),
        }
    }
}

impl RefreshState {
    pub fn apply(&mut self, generation: u64, reading: Reading) -> bool {
        let i = index(reading.tool);
        if generation <= self.generations[i] || !self.tools.contains(&reading.tool) {
            return false;
        }
        self.generations[i] = generation;
        self.snapshot.readings[i] = reading;
        self.snapshot.revision += 1;
        true
    }

    /// What the windows show: the chosen tools in the chosen order.
    pub fn view(&self) -> Snapshot {
        Snapshot {
            revision: self.snapshot.revision,
            readings: self
                .tools
                .iter()
                .map(|tool| self.snapshot.readings[index(*tool)].clone())
                .collect(),
        }
    }

    pub fn select(&mut self, tools: Vec<Tool>) {
        for tool in Tool::ALL {
            if !tools.contains(&tool) {
                self.snapshot.readings[index(tool)] = Reading::empty(tool);
                self.accounts[index(tool)] = None;
            }
        }
        for (tool, worker) in &self.workers {
            if tools.contains(tool) && !self.tools.contains(tool) {
                worker.unpark();
            }
        }
        self.tools = tools;
        self.snapshot.revision += 1;
    }

    fn change_account(&mut self, tool: Tool, account: Option<u64>) -> bool {
        let i = index(tool);
        if account.is_none() {
            return false;
        }
        let old = self.accounts[i];
        self.accounts[i] = account;
        if old.is_none() || old == account {
            return false;
        }
        self.snapshot.readings[i] = Reading::empty(tool);
        self.changed_at[i] = chrono::Utc::now().timestamp();
        self.snapshot.revision += 1;
        true
    }

    fn merge_live(&mut self, account: u64, updates: providers::codex::Updates, now: i64) -> bool {
        if self.accounts[0] != Some(account) || !self.tools.contains(&Tool::Codex) {
            return false;
        }
        let reading = &mut self.snapshot.readings[0];
        let mut changed = false;
        for (i, (target, (time, value))) in [&mut reading.five, &mut reading.week]
            .into_iter()
            .zip(updates)
            .enumerate()
        {
            if time <= self.live.started.max(self.live.seen[i])
                || time > chrono::Utc::now().timestamp_millis()
                || value.is_none_or(|v| v.reset_at.is_some_and(|t| t <= now))
            {
                continue;
            }
            self.live.seen[i] = time;
            if *target != value {
                *target = value;
                changed = true;
            }
        }
        if changed {
            self.snapshot.revision += 1;
        }
        changed
    }

    fn finish_codex(
        &mut self,
        generation: u64,
        mut reading: Reading,
        account: Option<u64>,
    ) -> bool {
        if !self.tools.contains(&Tool::Codex) {
            return false;
        }
        let old = self.accounts[0];
        if old != account {
            self.accounts[0] = account;
            self.live.started = chrono::Utc::now().timestamp_millis();
            self.live.seen = [0; 2];
        }
        if account.is_none() || (old.is_some() && old != account) {
            reading.five = None;
            reading.week = None;
        } else if old == account {
            let previous = &self.snapshot.readings[0];
            for (i, (target, current)) in [&mut reading.five, &mut reading.week]
                .into_iter()
                .zip([previous.five, previous.week])
                .enumerate()
            {
                if self.live.seen[i] > self.live.started || target.is_none() {
                    *target = current;
                }
            }
        }
        if self.snapshot.readings[0] == reading {
            self.generations[0] = generation;
            return false;
        }
        self.apply(generation, reading)
    }

    fn expire(&mut self, now: i64) -> bool {
        let mut changed = false;
        for item in &mut self.snapshot.readings {
            for limit in [&mut item.five, &mut item.week] {
                if limit.is_some_and(|l| l.reset_at.is_some_and(|t| t <= now)) {
                    *limit = None;
                    changed = true;
                }
            }
        }
        if changed {
            self.snapshot.revision += 1;
        }
        changed
    }
}

pub type Shared = Arc<Mutex<RefreshState>>;
#[tauri::command]
pub fn snapshot(state: State<'_, Shared>) -> Snapshot {
    state.lock().unwrap().view()
}

fn publish(app: &AppHandle, state: &RefreshState) {
    let view = state.view();
    app.state::<crate::ui::Mini>().update_mini(&view);
    let _ = app.emit("usage-changed", &view);
}

/// Shows only these tools from now on, and asks about newly added ones at once.
pub fn choose(app: &AppHandle, tools: Vec<Tool>) {
    let shared = app.state::<Shared>();
    let mut state = shared.lock().unwrap();
    state.select(tools);
    publish(app, &state);
}

fn is_fast(app: &AppHandle) -> bool {
    app.state::<crate::ui::modes::Shared>().fast()
}

fn root(tool: Tool) -> Option<PathBuf> {
    let (key, folder) = match tool {
        Tool::Codex => ("CODEX_HOME", ".codex"),
        Tool::Claude => ("CLAUDE_CONFIG_DIR", ".claude"),
        Tool::Agy => return super::agy_watch::brain_dir(),
    };
    std::env::var_os(key)
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(folder)))
}

const INTERVAL: Duration = Duration::from_secs(60);

pub fn start(app: &AppHandle) {
    let shared = app.state::<Shared>().inner().clone();
    for tool in Tool::ALL {
        let state = shared.clone();
        let handle = app.clone();
        let worker = std::thread::spawn(move || {
            let mut generation = 0;
            let mut tokens = TokenIndex::default();
            loop {
                while !state.lock().unwrap().tools.contains(&tool) {
                    std::thread::park();
                }
                let started = Instant::now();
                generation += 1;
                let now = chrono::Local::now();
                if tool == Tool::Codex {
                    state.lock().unwrap().live.started = now.timestamp_millis();
                }
                let (mut reading, account) =
                    providers::collect_with_identity(tool, now.timestamp());
                reading.tokens = root(tool).and_then(|dir| tokens.read(tool, &dir, now));
                let mut guard = state.lock().unwrap();
                if tool == Tool::Codex {
                    if guard.finish_codex(generation, reading, account) {
                        publish(&handle, &guard);
                    }
                } else {
                    if guard.change_account(tool, account) || account.is_none() {
                        reading.five = None;
                        reading.week = None;
                    }
                    if tool == Tool::Claude && guard.changed_at[index(tool)] > 0 {
                        let limits = claude_limits(&guard, now.timestamp());
                        (reading.five, reading.week) = limits;
                    }
                    if guard.apply(generation, reading) {
                        publish(&handle, &guard)
                    }
                }
                drop(guard);
                std::thread::park_timeout(INTERVAL.saturating_sub(started.elapsed()));
            }
        });
        let worker = (tool, worker.thread().clone());
        shared.lock().unwrap().workers.push(worker);
    }
    if let Some((_, agy)) = shared
        .lock()
        .unwrap()
        .workers
        .iter()
        .find(|(t, _)| *t == Tool::Agy)
        .cloned()
    {
        let state = shared.clone();
        let handle = app.clone();
        crate::usage::agy_watch::start(
            move || is_fast(&handle) && state.lock().unwrap().tools.contains(&Tool::Agy),
            agy,
        );
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let mut live = providers::codex::Live::default();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let fast = is_fast(&handle);
            // Starting over skips what was logged while this was off.
            if !fast {
                live = Default::default();
            }
            let account = shared.lock().unwrap().accounts[0].filter(|_| fast);
            let updates = account.and_then(|key| {
                root(Tool::Codex).map(|dir| {
                    live.scan(&dir.join("sessions"), key, chrono::Utc::now().timestamp())
                })
            });
            let mut guard = shared.lock().unwrap();
            let now = chrono::Utc::now().timestamp();
            let mut changed = guard.expire(now);
            if let (Some(key), Some(updates)) = (account, updates) {
                changed |= guard.merge_live(key, updates, now);
            }
            let limits = claude_limits(&guard, now);
            let claude = &mut guard.snapshot.readings[index(Tool::Claude)];
            if claude.email.is_some() && (claude.five, claude.week) != limits {
                (claude.five, claude.week) = limits;
                guard.snapshot.revision += 1;
                changed = true;
            }
            if changed {
                publish(&handle, &guard)
            }
        }
    });
}

fn claude_limits(
    state: &RefreshState,
    now: i64,
) -> (
    Option<crate::usage::model::Limit>,
    Option<crate::usage::model::Limit>,
) {
    crate::claude::statusline::location()
        .map(|path| {
            crate::claude::statusline::read_since(&path, now, state.changed_at[index(Tool::Claude)])
                .map_or((None, None), |saved| (saved.five, saved.week))
        })
        .unwrap_or_default()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn reading(tool: Tool, used: f64) -> Reading {
        let mut item = Reading::empty(tool);
        item.five = Some(Limit {
            used,
            reset_at: Some(100),
        });
        item
    }
    #[test]
    fn reject_late_result() {
        let mut state = RefreshState::default();
        state.apply(1, reading(Tool::Claude, 20.));
        state.apply(3, reading(Tool::Claude, 40.));
        assert!(!state.apply(2, reading(Tool::Claude, 80.)));
        assert_eq!(state.snapshot.readings[1].five.unwrap().used, 40.);
    }
    #[test]
    fn view_follows_selection() {
        let mut state = RefreshState::default();
        state.apply(1, reading(Tool::Codex, 34.));
        state.apply(1, reading(Tool::Claude, 10.));
        let shown = |state: &RefreshState| -> Vec<_> {
            let readings = state.view().readings;
            readings
                .iter()
                .map(|r| (r.tool, r.five.map(|v| v.used)))
                .collect()
        };
        let before = state.view().revision;
        state.select(vec![Tool::Agy, Tool::Codex]);
        assert_eq!(shown(&state), [(Tool::Agy, None), (Tool::Codex, Some(34.))]);
        assert!(state.view().revision > before);
        // A tool that comes back starts over instead of showing its old value.
        state.select(vec![Tool::Claude]);
        assert_eq!(shown(&state), [(Tool::Claude, None)]);
    }
    #[test]
    fn unselected_result_is_dropped() {
        let mut state = RefreshState::default();
        state.select(vec![Tool::Codex]);
        assert!(!state.apply(9, reading(Tool::Claude, 20.)));
        state.select(vec![Tool::Codex, Tool::Claude]);
        assert!(state.view().readings[1].five.is_none());
    }
    #[test]
    fn partial_failure() {
        let mut state = RefreshState::default();
        state.apply(1, reading(Tool::Codex, 35.));
        state.apply(1, reading(Tool::Claude, 10.));
        state.apply(1, Reading::empty(Tool::Agy));
        assert_eq!(state.snapshot.readings[0].five.unwrap().used, 35.);
        assert_eq!(state.snapshot.readings[1].five.unwrap().used, 10.);
        assert!(state.snapshot.readings[2].five.is_none());
    }
    #[test]
    fn same_revision() {
        let mut state = RefreshState::default();
        state.apply(1, reading(Tool::Codex, 34.));
        let item = state.snapshot.clone();
        assert_eq!(item.revision, 1);
        assert_eq!(item.readings[0].five.unwrap().used, 34.);
        state.expire(100);
        assert_eq!(state.snapshot.revision, 2);
        assert!(state.snapshot.readings[0].five.is_none());
    }
    #[test]
    fn switch_invalidates_old_limit() {
        let mut state = RefreshState::default();
        state.apply(1, reading(Tool::Claude, 20.));
        state.change_account(Tool::Claude, Some(1));
        assert!(state.change_account(Tool::Claude, Some(2)));
        assert!(state.snapshot.readings[1].five.is_none());
    }
}
#[cfg(test)]
mod live_tests {
    use super::*;
    #[test]
    fn live_order_partial_and_recovery() {
        let mut state = RefreshState::default();
        state.accounts[0] = Some(1);
        state.live.started = 100;
        let mut direct = Reading::empty(Tool::Codex);
        direct.week = Some(Limit {
            used: 20.,
            reset_at: Some(200),
        });
        state.apply(1, direct.clone());
        let value = Some(Limit {
            used: 30.,
            reset_at: Some(200),
        });
        assert!(!state.merge_live(1, [(99, value), (0, None)], 10));
        assert!(state.merge_live(1, [(101, value), (0, None)], 10));
        assert!(!state.merge_live(1, [(102, value), (0, None)], 10));
        assert_eq!(state.snapshot.readings[0].week, direct.week);
        assert!(!state.merge_live(1, [(103, value), (0, None)], 200));
        state.finish_codex(2, direct.clone(), Some(1));
        assert_eq!(state.snapshot.readings[0].five, value);
        state.live.started = 110;
        direct.five = Some(Limit {
            used: 10.,
            reset_at: Some(200),
        });
        state.finish_codex(3, direct.clone(), Some(1));
        assert_eq!(state.snapshot.readings[0].five, direct.five);
        state.finish_codex(4, direct, Some(2));
        assert!(!state.merge_live(1, [(120, value), (0, None)], 10));
        assert!(!state.merge_live(2, [(120, value), (0, None)], 10));
    }
}
