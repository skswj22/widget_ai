use super::{Identity, Windows, identity, query};
use crate::usage::model::valid_limit;
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

pub(super) fn account(now: i64) -> (Option<Identity>, Option<Windows>) {
    let input = concat!(
        r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"widget_ai","version":""#,
        env!("CARGO_PKG_VERSION"),
        r#""}}}"#,
        "\n",
        r#"{"method":"initialized"}"#,
        "\n",
        r#"{"id":2,"method":"account/read","params":{"refreshToken":false}}"#,
        "\n",
        r#"{"id":3,"method":"account/rateLimits/read"}"#,
        "\n"
    );
    query("codex", &["app-server"], Some(input))
        .map(|text| replies(&text, now))
        .unwrap_or_default()
}

pub(super) fn replies(text: &str, now: i64) -> (Option<Identity>, Option<Windows>) {
    let mut found = (None, None);
    for reply in text
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
    {
        let account = &reply["result"]["account"];
        if let Some(email) = account["email"].as_str() {
            found.0 = identity(email, account["planType"].as_str());
        }
        let limits = &reply["result"]["rateLimits"];
        if limits.is_object() {
            let keys = ["windowDurationMins", "usedPercent", "resetsAt"];
            found.1 = Some(windows(limits, keys, now));
        }
    }
    found
}

fn latest<'a>(lines: impl Iterator<Item = &'a str>) -> Option<(String, Value)> {
    lines
        .filter(|line| line.contains("\"token_count\"") && line.contains("\"rate_limits\""))
        .filter_map(|line| {
            let event: Value = serde_json::from_str(line).ok()?;
            let data = &event["payload"];
            if data["type"] != "token_count" || data["rate_limits"]["limit_id"] != "codex" {
                return None;
            }
            Some((
                event["timestamp"].as_str()?.to_owned(),
                data["rate_limits"].clone(),
            ))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
}

const LOGGED: [&str; 3] = ["window_minutes", "used_percent", "resets_at"];

fn windows(data: &Value, [span, used, reset]: [&str; 3], now: i64) -> Windows {
    let get = |minutes: i64| {
        let window = [&data["primary"], &data["secondary"]]
            .into_iter()
            .find(|item| item[span].as_i64() == Some(minutes))?;
        valid_limit(window[used].as_f64()?, window[reset].as_i64(), now)
    };
    (get(300), get(10080))
}

#[cfg(test)]
pub(super) fn limits<'a>(lines: impl Iterator<Item = &'a str>, now: i64) -> Windows {
    latest(lines)
        .map(|(_, data)| windows(&data, LOGGED, now))
        .unwrap_or_default()
}

#[cfg(test)]
pub(super) fn newest(mut files: Vec<PathBuf>, now: i64) -> Windows {
    files.sort_by_cached_key(|p| std::cmp::Reverse(super::last_event(p)));
    let mut best: Option<(String, Value)> = None;
    for file in files {
        // Sorted by last event, so no later file can hold a newer limit.
        let known = best
            .as_ref()
            .and_then(|b| chrono::DateTime::parse_from_rfc3339(&b.0).ok());
        if known.is_some_and(|time| super::last_event(&file).is_none_or(|last| time >= last)) {
            break;
        }
        let Ok(file) = fs::File::open(file) else {
            continue;
        };
        let lines: Vec<_> = BufReader::new(file)
            .lines()
            .map_while(Result::ok)
            .filter(|l| l.contains("\"token_count\""))
            .collect();
        let found = latest(lines.iter().map(String::as_str));
        if best.as_ref().map(|b| &b.0) < found.as_ref().map(|f| &f.0) {
            best = found;
        }
    }
    best.map(|(_, data)| windows(&data, LOGGED, now))
        .unwrap_or_default()
}
pub(crate) type Updates = [(i64, Option<crate::usage::model::Limit>); 2];

#[derive(Default)]
pub(crate) struct Live {
    account: Option<u64>,
    next_idle: usize,
    #[cfg(test)]
    opened: usize,
    files: std::collections::HashMap<PathBuf, Cursor>,
    owners: std::collections::HashMap<u64, u64>,
}

#[derive(Default)]
struct Cursor {
    offset: u64,
    length: u64,
    created: Option<std::time::SystemTime>,
    blocked: bool,
    active: u8,
    owner: Option<u64>,
    tail: Vec<u8>,
}

impl Live {
    pub(crate) fn scan(&mut self, dir: &Path, account: u64, now: i64) -> Updates {
        #[cfg(test)]
        {
            self.opened = 0;
        }
        let initial = self.account != Some(account);
        let switched = initial && self.account.is_some();

        self.account = Some(account);
        let mut paths = Vec::new();
        super::jsonl_files(dir, &mut paths);
        let mut updates = Updates::default();
        let mut idle = Vec::new();
        for path in paths {
            let cursor = self.files.entry(path.clone()).or_default();
            if initial {
                *cursor = Cursor {
                    blocked: switched,
                    ..Default::default()
                };
            }
            if cursor.blocked {
                continue;
            }
            if !initial && cursor.created.is_some() && cursor.active == 0 {
                idle.push(path);
                continue;
            }
            #[cfg(test)]
            {
                self.opened += 1;
            }
            let _ = cursor.read(&path, initial, now, account, &mut self.owners, &mut updates);
        }
        idle.sort_unstable();
        for _ in 0..idle.len().min(128) {
            self.next_idle %= idle.len();
            let path = &idle[self.next_idle];
            self.next_idle += 1;
            #[cfg(test)]
            {
                self.opened += 1;
            }
            let _ = self.files.get_mut(path).unwrap().read(
                path,
                false,
                now,
                account,
                &mut self.owners,
                &mut updates,
            );
        }
        updates
    }
}

impl Cursor {
    fn read(
        &mut self,
        path: &Path,
        initial: bool,
        now: i64,
        account: u64,
        owners: &mut std::collections::HashMap<u64, u64>,
        updates: &mut Updates,
    ) -> std::io::Result<()> {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = fs::File::open(path)?;
        let meta = file.metadata()?;
        let length = meta.len();
        self.active = self.active.saturating_sub(1);
        if !initial && length > self.length {
            self.active = 30;
        }
        let created = meta.created().ok();
        if created == self.created && length == self.length {
            return Ok(());
        }
        let mut replaced = created != self.created || length < self.length;
        if !replaced && !self.tail.is_empty() {
            file.seek(SeekFrom::Start(self.offset - self.tail.len() as u64))?;
            let mut bytes = vec![0; self.tail.len()];
            file.read_exact(&mut bytes)?;
            replaced = bytes != self.tail;
        }
        if replaced {
            self.tail.clear();
            self.offset = 0;
            self.length = 0;
            self.created = created;
            self.owner = None;
        }
        if self.length == 0 && length > 0 {
            file.seek(SeekFrom::Start(0))?;
            let mut first = BufReader::new(&file);
            let mut header = String::new();
            first.read_line(&mut header)?;
            self.owner = serde_json::from_str::<Value>(&header).ok().and_then(|v| {
                v["payload"]["creator_account_id"].as_str().map(|id| {
                    use std::hash::{Hash, Hasher};
                    let mut hash = std::collections::hash_map::DefaultHasher::new();
                    id.hash(&mut hash);
                    hash.finish()
                })
            });
        }
        if initial {
            self.offset = length;
        } else if self
            .owner
            .is_some_and(|id| *owners.entry(id).or_insert(account) != account)
        {
            self.blocked = true;
            return Ok(());
        }
        if length == self.length {
            return Ok(());
        }
        let mut reader = BufReader::new(file);
        reader.seek(SeekFrom::Start(self.offset))?;
        let mut line = Vec::new();
        loop {
            line.clear();
            if reader.read_until(b'\n', &mut line)? == 0 || line.last() != Some(&b'\n') {
                break;
            }
            self.offset += line.len() as u64;
            if memchr::memmem::find(&line, b"\"token_count\"").is_none() {
                continue;
            }
            let Ok(text) = std::str::from_utf8(&line) else {
                continue;
            };
            let Some((time, data)) = latest(std::iter::once(text)) else {
                continue;
            };
            let Ok(time) = chrono::DateTime::parse_from_rfc3339(&time) else {
                continue;
            };
            let (five, week) = windows(&data, LOGGED, now);
            for (slot, value) in updates.iter_mut().zip([five, week]) {
                if value.is_some() && time.timestamp_millis() > slot.0 {
                    *slot = (time.timestamp_millis(), value);
                }
            }
        }
        let size = self.offset.min(64) as usize;
        self.tail.resize(size, 0);
        reader.seek(SeekFrom::Start(self.offset - size as u64))?;
        reader.read_exact(&mut self.tail)?;
        self.length = length;
        Ok(())
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    use std::io::Write;

    fn event(used: u8) -> String {
        serde_json::json!({"timestamp":"2026-01-01T00:00:01Z","payload":{
            "type":"token_count","rate_limits":{"limit_id":"codex",
            "primary":{"window_minutes":300,"used_percent":used,"resets_at":2000000000},
            "secondary":null}}})
        .to_string()
    }

    #[test]
    fn live_resume_partial_and_truncation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.jsonl");
        fs::write(&path, format!("{}\n", event(1))).unwrap();
        let mut live = Live::default();
        assert!(live.scan(dir.path(), 1, 0)[0].1.is_none());
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        write!(file, "{}{}", " ".repeat(700_000), event(2)).unwrap();
        assert!(live.scan(dir.path(), 1, 0)[0].1.is_none());
        writeln!(file).unwrap();
        assert_eq!(live.scan(dir.path(), 1, 0)[0].1.unwrap().used, 2.);
        drop(file);
        fs::write(&path, format!("{}\n", event(3))).unwrap();
        assert_eq!(live.scan(dir.path(), 1, 0)[0].1.unwrap().used, 3.);
        fs::write(&path, format!("{}\n{}\n", event(4), event(5))).unwrap();
        assert_eq!(live.scan(dir.path(), 1, 0)[0].1.unwrap().used, 4.);
    }

    #[test]
    fn live_old_owners_do_not_claim_new_account() {
        let dir = tempfile::tempdir().unwrap();
        let mut live = Live::default();
        for id in ["a", "b"] {
            let header = serde_json::json!({"payload":{"creator_account_id":id}});
            fs::write(
                dir.path().join(format!("{id}.jsonl")),
                format!("{header}\n"),
            )
            .unwrap();
        }
        live.scan(dir.path(), 1, 0);
        live.scan(dir.path(), 2, 0);
        let header = r#"{"payload":{"creator_account_id":"b"}}"#;
        fs::write(
            dir.path().join("new.jsonl"),
            format!("{header}\n{}\n", event(4)),
        )
        .unwrap();
        assert_eq!(live.scan(dir.path(), 2, 0)[0].1.unwrap().used, 4.);
    }

    #[test]
    fn live_bounded_idle_scan_finds_resumed_session() {
        let dir = tempfile::tempdir().unwrap();
        let mut live = Live::default();
        for i in 0..500 {
            fs::write(dir.path().join(format!("{i:03}.jsonl")), "\n").unwrap();
        }
        live.scan(dir.path(), 1, 0);
        let path = dir.path().join("499.jsonl");
        fs::write(&path, format!("\n{}\n", event(4))).unwrap();
        let mut found = false;
        for _ in 0..4 {
            found |= live.scan(dir.path(), 1, 0)[0].1.is_some();
            assert!(live.opened <= 128);
        }
        assert!(found);
        fs::write(&path, format!("\n{}\n{}\n", event(4), event(5))).unwrap();
        assert_eq!(live.scan(dir.path(), 1, 0)[0].1.unwrap().used, 5.);
    }

    #[test]
    fn live_owner_cannot_follow_account_change() {
        let dir = tempfile::tempdir().unwrap();
        let mut live = Live::default();
        let header = r#"{"payload":{"creator_account_id":"synthetic"}}"#;
        live.scan(dir.path(), 1, 0);
        fs::write(dir.path().join("old.jsonl"), format!("{header}\n")).unwrap();
        live.scan(dir.path(), 1, 0);
        live.scan(dir.path(), 2, 0);
        fs::write(
            dir.path().join("new.jsonl"),
            format!("{header}\n{}\n", event(4)),
        )
        .unwrap();
        assert!(live.scan(dir.path(), 2, 0)[0].1.is_none());
    }

    #[test]
    fn live_new_file_and_account_boundary() {
        let dir = tempfile::tempdir().unwrap();
        let mut live = Live::default();
        live.scan(dir.path(), 1, 0);
        let path = dir.path().join("new.jsonl");
        fs::write(&path, format!("{}\n", event(4))).unwrap();
        assert_eq!(live.scan(dir.path(), 1, 0)[0].1.unwrap().used, 4.);
        assert!(live.scan(dir.path(), 2, 0)[0].1.is_none());
        fs::write(&path, format!("{}\n{}\n", event(4), event(5))).unwrap();
        assert!(live.scan(dir.path(), 2, 0)[0].1.is_none());
    }
}
