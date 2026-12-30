use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    thread::Thread,
    time::{Duration, Instant},
};

const TICK: Duration = Duration::from_secs(1);
const QUIET: Duration = Duration::from_secs(2);
const COOLDOWN: Duration = Duration::from_secs(15);
const DISCOVER: Duration = Duration::from_secs(5);
const HOT_LIMIT: usize = 4;
const PENDING_LIMIT: usize = 4;
const MAX_OPEN: usize = 16;

#[derive(Default)]
struct Trigger {
    dirty_since: Option<Instant>,
    last_growth: Option<Instant>,
    last_wake: Option<Instant>,
}

impl Trigger {
    fn step(&mut self, now: Instant, grew: bool) -> bool {
        if grew {
            self.dirty_since.get_or_insert(now);
            self.last_growth = Some(now);
        }
        let (Some(since), Some(last)) = (self.dirty_since, self.last_growth) else {
            return false;
        };
        let ready = self
            .last_wake
            .is_none_or(|w| now.duration_since(w) >= COOLDOWN);
        let quiet = now.duration_since(last) >= QUIET;
        let long = now.duration_since(since) >= COOLDOWN;
        if ready && (quiet || long) {
            self.dirty_since = None;
            self.last_growth = None;
            self.last_wake = Some(now);
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
struct Tracker {
    known: HashMap<PathBuf, u64>,
    initialized: bool,
}

impl Tracker {
    fn observe(&mut self, path: &Path, len: Option<u64>) -> bool {
        let Some(len) = len else {
            self.known.remove(path);
            return false;
        };
        let previous = self.known.insert(path.to_path_buf(), len);
        if !self.initialized {
            return false;
        }
        match previous {
            Some(old) => len > old,
            None => len > 0,
        }
    }

    fn finish_seed(&mut self) {
        self.initialized = true;
    }
}

#[derive(Default)]
struct Scanner {
    tracker: Tracker,
    all: Vec<PathBuf>,
    hot: Vec<PathBuf>,
    pending: Vec<PathBuf>,
    cursor: usize,
    last_discover: Option<Instant>,
}

impl Scanner {
    fn discover(&mut self, root: &Path) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(root) else {
            self.all.clear();
            self.hot.clear();
            self.pending.clear();
            return Vec::new();
        };
        let mut paths = Vec::new();
        let mut fresh = Vec::new();
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                let transcript = entry
                    .path()
                    .join(".system_generated")
                    .join("logs")
                    .join("transcript.jsonl");
                if self.tracker.initialized && !self.all.contains(&transcript) {
                    fresh.push(transcript.clone());
                }
                paths.push(transcript);
            }
        }
        self.all = paths;
        self.hot.retain(|p| self.all.contains(p));
        self.pending.retain(|p| self.all.contains(p));
        if self.cursor >= self.all.len() {
            self.cursor = 0;
        }
        fresh
    }

    fn promote(&mut self, path: PathBuf) {
        self.pending.retain(|p| p != &path);
        self.hot.retain(|p| p != &path);
        self.hot.insert(0, path);
        self.hot.truncate(HOT_LIMIT);
    }

    fn watch_new(&mut self, path: PathBuf) {
        if self.hot.contains(&path) {
            return;
        }
        self.pending.retain(|p| p != &path);
        self.pending.insert(0, path);
        self.pending.truncate(PENDING_LIMIT);
    }

    fn seed(&mut self, root: &Path, now: Instant) {
        let _ = self.discover(root);
        for path in &self.all {
            let _ = self.tracker.observe(path, file_len(path));
        }
        self.tracker.finish_seed();
        self.last_discover = Some(now);
    }

    /// Opens at most `MAX_OPEN` (16) files per tick: active (`hot`), newly created (`pending`), and round-robin sweep.
    fn poll(&mut self, root: &Path, now: Instant) -> bool {
        if !self.tracker.initialized {
            self.seed(root, now);
            return false;
        }
        if self
            .last_discover
            .is_none_or(|t| now.duration_since(t) >= DISCOVER)
        {
            self.last_discover = Some(now);
            for path in self.discover(root) {
                self.watch_new(path);
            }
        }

        let mut batch = self.hot.clone();
        for path in &self.pending {
            if !batch.contains(path) {
                batch.push(path.clone());
            }
        }

        let total = self.all.len();
        if total > 0 {
            let limit = MAX_OPEN.min(total);
            let mut steps = 0;
            while batch.len() < limit && steps < total {
                let path = &self.all[self.cursor];
                self.cursor = (self.cursor + 1) % total;
                steps += 1;
                if !batch.contains(path) {
                    batch.push(path.clone());
                }
            }
        }

        let mut grew = false;
        let mut promoted = Vec::new();
        for path in batch {
            if self.tracker.observe(&path, file_len(&path)) {
                grew = true;
                promoted.push(path);
            }
        }
        for path in promoted {
            self.promote(path);
        }
        grew
    }
}

/// Opens the file so Windows returns the live length even while another process keeps it open.
fn file_len(path: &Path) -> Option<u64> {
    fs::File::open(path).ok()?.metadata().ok().map(|m| m.len())
}

fn brain_dir() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("USERPROFILE")?)
            .join(".gemini")
            .join("antigravity-cli")
            .join("brain"),
    )
}

pub fn start(selected: impl Fn() -> bool + Send + 'static, wake: Thread) {
    std::thread::spawn(move || {
        let mut scanner = Scanner::default();
        let mut trigger = Trigger::default();
        loop {
            if !selected() {
                scanner = Scanner::default();
                trigger = Trigger::default();
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
            let Some(root) = brain_dir().filter(|p| p.is_dir()) else {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            };
            let now = Instant::now();
            let grew = scanner.poll(&root, now);
            if trigger.step(now, grew) {
                wake.unpark();
            }
            std::thread::sleep(TICK);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64) -> Instant {
        // Monotonic base for deterministic tests.
        static BASE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *BASE.get_or_init(Instant::now) + Duration::from_secs(secs)
    }

    #[test]
    fn wakes_after_growth_stops() {
        let mut t = Trigger::default();
        assert!(!t.step(at(0), true));
        assert!(!t.step(at(1), false));
        assert!(t.step(at(2), false));
        assert!(!t.step(at(3), false));
    }

    #[test]
    fn wakes_during_long_continuous_growth() {
        let mut t = Trigger::default();
        for s in 0..15 {
            assert!(!t.step(at(s), true), "should not wake at {s}s");
        }
        assert!(t.step(at(15), true));
        for s in 16..31 {
            assert!(!t.step(at(s), true), "should respect cooldown at {s}s");
        }
        assert!(t.step(at(31), true));
    }

    #[test]
    fn cooldown_defers_and_then_wakes() {
        let mut t = Trigger::default();
        assert!(!t.step(at(0), true));
        assert!(t.step(at(2), false));
        // New growth arrives 3s after wake (t=5); quiet by t=7, but cooldown lasts until t=17.
        assert!(!t.step(at(5), true));
        for s in 6..17 {
            assert!(!t.step(at(s), false), "should stay deferred at {s}s");
        }
        assert!(t.step(at(17), false));
        assert!(!t.step(at(18), false));
    }

    #[test]
    fn ignores_existing_files_and_catches_new_conversations() {
        let mut tr = Tracker::default();
        let old = PathBuf::from("a/transcript.jsonl");
        let fresh = PathBuf::from("b/transcript.jsonl");
        assert!(!tr.observe(&old, Some(500)));
        tr.finish_seed();
        // Same size does not wake.
        assert!(!tr.observe(&old, Some(500)));
        // Growth wakes.
        assert!(tr.observe(&old, Some(620)));
        // Brand-new conversation after startup wakes immediately when non-empty.
        assert!(tr.observe(&fresh, Some(100)));
        assert!(!tr.observe(&fresh, Some(100)));
    }

    #[test]
    fn handles_shrink_and_delete_without_waking() {
        let mut tr = Tracker::default();
        let p = PathBuf::from("c/transcript.jsonl");
        assert!(!tr.observe(&p, Some(500)));
        tr.finish_seed();
        // Truncated file does not wake, but resets baseline so later growth wakes.
        assert!(!tr.observe(&p, Some(100)));
        assert!(tr.observe(&p, Some(150)));
        // Deleted file does not error or wake; recreated non-empty file wakes.
        assert!(!tr.observe(&p, None));
        assert!(tr.observe(&p, Some(40)));
    }

    #[test]
    fn scanner_tracks_resumed_and_new_conversations() {
        let dir = tempfile::tempdir().unwrap();
        let write_transcript = |id: &str, body: &str| {
            let p = dir
                .path()
                .join(id)
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, body).unwrap();
            p
        };
        let old = write_transcript("old-conv", "initial\n");
        let mut scanner = Scanner::default();
        // Seed ignores already-existing conversation.
        assert!(!scanner.poll(dir.path(), at(0)));
        assert!(!scanner.poll(dir.path(), at(1)));
        // Resumed old conversation grows -> detected.
        fs::write(&old, "initial\nmore\n").unwrap();
        assert!(scanner.poll(dir.path(), at(2)));
        assert!(!scanner.poll(dir.path(), at(3)));
        // New conversation created after startup -> discovered at t=6 (>= 5s).
        let _fresh = write_transcript("new-conv", "hello\n");
        assert!(scanner.poll(dir.path(), at(6)));
        assert!(!scanner.poll(dir.path(), at(7)));
    }

    #[test]
    fn empty_folders_do_not_evict_active_conversation() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..20 {
            let logs = dir
                .path()
                .join(format!("c{i:02}"))
                .join(".system_generated")
                .join("logs");
            fs::create_dir_all(logs).unwrap();
        }
        let mut active = PathBuf::new();
        for i in 20..60 {
            let p = dir
                .path()
                .join(format!("c{i:02}"))
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "init\n").unwrap();
            if i == 59 {
                active = p;
            }
        }
        let mut scanner = Scanner::default();
        assert!(!scanner.poll(dir.path(), at(0)));

        let mut seen = false;
        let mut content = String::from("init\n");
        for t in 1..=39 {
            content.push_str("line\n");
            fs::write(&active, &content).unwrap();
            let grew = scanner.poll(dir.path(), at(t));
            if seen {
                assert!(grew, "active conversation was evicted at t={t}");
            } else if grew {
                seen = true;
            }
        }
        assert!(seen, "active conversation was never detected");
        // Empty folders must never enter the hot list.
        assert_eq!(scanner.hot, vec![active]);

        // If an empty folder later gets a transcript, it is detected as a new conversation.
        let late = dir
            .path()
            .join("c00")
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        fs::write(&late, "first\n").unwrap();
        let mut found_late = false;
        for t in 40..=48 {
            if scanner.poll(dir.path(), at(t)) {
                found_late = true;
                break;
            }
        }
        assert!(
            found_late,
            "late transcript in empty folder was not detected"
        );
    }

    #[test]
    fn delayed_transcript_in_new_folder_is_detected_promptly() {
        for delay in [6_u64, 12, 20, 40] {
            let dir = tempfile::tempdir().unwrap();
            for i in 0..280 {
                let p = dir
                    .path()
                    .join(format!("c{i:03}"))
                    .join(".system_generated")
                    .join("logs")
                    .join("transcript.jsonl");
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(&p, "init\n").unwrap();
            }
            let mut scanner = Scanner::default();
            assert!(!scanner.poll(dir.path(), at(0)));

            // New conversation folder appears at t=1, but transcript.jsonl is written `delay` seconds later.
            let logs = dir
                .path()
                .join("c999")
                .join(".system_generated")
                .join("logs");
            fs::create_dir_all(&logs).unwrap();
            let transcript = logs.join("transcript.jsonl");

            let mut detected_at = None;
            for t in 1..=(delay + 2) {
                if t == delay {
                    fs::write(&transcript, "first\n").unwrap();
                }
                if scanner.poll(dir.path(), at(t)) {
                    detected_at = Some(t);
                    break;
                }
            }
            let lag = detected_at
                .expect("new conversation transcript was not detected")
                .saturating_sub(delay);
            assert!(
                lag <= 1,
                "delay={delay}s: expected detection within 1s, took {lag}s"
            );
        }
    }
}
