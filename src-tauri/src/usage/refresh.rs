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
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize, Clone)]
pub struct Snapshot {
    pub revision: u64,
    pub readings: Vec<Reading>,
}

const TOOLS: [Tool; 3] = [Tool::Codex, Tool::Claude, Tool::Agy];
fn index(tool: Tool) -> usize {
    match tool {
        Tool::Codex => 0,
        Tool::Claude => 1,
        Tool::Agy => 2,
    }
}

pub struct RefreshState {
    snapshot: Snapshot,
    generations: [u64; 3],
    accounts: [Option<u64>; 3],
    changed_at: [i64; 3],
}

impl Default for RefreshState {
    fn default() -> Self {
        Self {
            snapshot: Snapshot {
                revision: 0,
                readings: TOOLS.map(Reading::empty).to_vec(),
            },
            generations: [0; 3],
            accounts: [None; 3],
            changed_at: [0; 3],
        }
    }
}

impl RefreshState {
    pub fn apply(&mut self, generation: u64, reading: Reading) -> bool {
        let i = index(reading.tool);
        if generation <= self.generations[i] {
            return false;
        }
        self.generations[i] = generation;
        self.snapshot.readings[i] = reading;
        self.snapshot.revision += 1;
        true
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
    state.lock().unwrap().snapshot.clone()
}

fn publish(app: &AppHandle, state: &RefreshState) {
    app.state::<crate::ui::Mini>().update_mini(&state.snapshot);
    let _ = app.emit("usage-changed", &state.snapshot);
}

fn interval(tool: Tool) -> Duration {
    Duration::from_secs(match tool {
        Tool::Codex => 60,
        // Claude's usage service refuses clients that ask too often.
        Tool::Claude | Tool::Agy => 120,
    })
}

fn root(tool: Tool) -> Option<PathBuf> {
    let (key, folder) = match tool {
        Tool::Codex => ("CODEX_HOME", ".codex"),
        Tool::Claude => ("CLAUDE_CONFIG_DIR", ".claude"),
        Tool::Agy => return None,
    };
    std::env::var_os(key)
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(folder)))
}

pub fn start(app: &AppHandle) {
    let shared = app.state::<Shared>().inner().clone();
    for tool in TOOLS {
        let state = shared.clone();
        let handle = app.clone();
        std::thread::spawn(move || {
            let mut generation = 0;
            let mut tokens = TokenIndex::default();
            loop {
                let started = Instant::now();
                generation += 1;
                let now = chrono::Local::now();
                let (mut reading, account) =
                    providers::collect_with_identity(tool, now.timestamp());
                reading.tokens = root(tool).and_then(|dir| tokens.read(tool, &dir, now));
                let mut guard = state.lock().unwrap();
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
                drop(guard);
                std::thread::sleep(interval(tool).saturating_sub(started.elapsed()));
            }
        });
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let mut guard = shared.lock().unwrap();
            let now = chrono::Utc::now().timestamp();
            let mut changed = guard.expire(now);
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
