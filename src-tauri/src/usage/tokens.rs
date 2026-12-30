use crate::usage::model::{Daily, Tool};
use chrono::{DateTime, Days, Local, NaiveDate};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Default)]
pub struct TokenIndex {
    files: HashMap<PathBuf, FileUsage>,
}

#[derive(Default)]
struct FileUsage {
    created: Option<SystemTime>,
    changed: Option<SystemTime>,
    offset: u64,
    last_total: u64,
    days: HashMap<NaiveDate, u64>,
    messages: HashMap<String, (i64, NaiveDate, u64)>,
}

fn sum(usage: &Value, keys: &[&str]) -> u64 {
    keys.iter().filter_map(|key| usage[*key].as_u64()).sum()
}

impl FileUsage {
    fn update(&mut self, tool: Tool, path: &Path, since: NaiveDate) -> std::io::Result<()> {
        let file = fs::File::open(path)?;
        let meta = file.metadata()?;
        let created = meta.created().ok();
        let changed = meta.modified().ok();
        if self.created != created
            || meta.len() < self.offset
            || (self.offset == meta.len() && self.changed != changed)
        {
            *self = Self::default();
            self.created = created;
        }
        if self.changed == changed && self.offset == meta.len() {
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
            let needle = match tool {
                Tool::Codex => b"\"total_token_usage\"".as_slice(),
                Tool::Claude => b"\"usage\"".as_slice(),
                Tool::Agy => b"\"input_tokens\"".as_slice(),
            };
            if memchr::memmem::find(&line, needle).is_none() {
                continue;
            }
            let Ok(event) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            let Some(time) = crate::usage::providers::event_time(&event) else {
                continue;
            };
            let date = time.with_timezone(&Local).date_naive();
            if tool == Tool::Codex {
                if event["payload"]["type"] != "token_count" {
                    continue;
                }
                let Some(total) =
                    event["payload"]["info"]["total_token_usage"]["total_tokens"].as_u64()
                else {
                    continue;
                };
                let delta = total.checked_sub(self.last_total).unwrap_or(total);
                self.last_total = total;
                if date >= since {
                    *self.days.entry(date).or_default() += delta;
                }
            } else if tool == Tool::Agy {
                // Each call is one line and never repeats.
                if date >= since {
                    *self.days.entry(date).or_default() += sum(
                        &event,
                        &["input_tokens", "cache_read_tokens", "output_tokens"],
                    );
                }
            } else if date >= since && event["type"] == "assistant" {
                let msg = &event["message"];
                let usage = &msg["usage"];
                let Some(id) = msg["id"].as_str().or_else(|| event["uuid"].as_str()) else {
                    continue;
                };
                if !usage.is_object() {
                    continue;
                }
                let tokens = sum(
                    usage,
                    &[
                        "input_tokens",
                        "cache_creation_input_tokens",
                        "cache_read_input_tokens",
                        "output_tokens",
                    ],
                );
                let stamp = time.timestamp_millis();
                if self.messages.get(id).is_none_or(|m| stamp >= m.0) {
                    self.messages.insert(id.to_owned(), (stamp, date, tokens));
                }
            }
        }
        self.changed = changed;
        self.messages.retain(|_, m| m.1 >= since);
        self.days.retain(|d, _| *d >= since);
        Ok(())
    }
}

impl TokenIndex {
    pub fn read(&mut self, tool: Tool, root: &Path, now: DateTime<Local>) -> Option<Daily> {
        let dirs = match tool {
            Tool::Codex => &["sessions", "archived_sessions"][..],
            Tool::Claude => &["projects"][..],
            Tool::Agy => &[],
        };
        let today = now.date_naive();
        let first = today.checked_sub_days(Days::new(6))?;
        let mut files = Vec::new();
        for dir in dirs {
            crate::usage::providers::jsonl_files(&root.join(dir), &mut files);
        }
        if tool == Tool::Agy {
            files = crate::usage::agy_watch::transcripts(root).ok()?;
            files.retain(|path| path.is_file());
        }
        if files.is_empty() {
            return None;
        }
        let mut daily = Daily::default();
        let mut messages = HashMap::new();
        let mut seen = std::collections::HashSet::new();
        for path in files {
            if crate::usage::providers::last_event(&path)
                .is_some_and(|t| t.with_timezone(&Local).date_naive() < first)
            {
                continue;
            }
            let usage = self.files.entry(path.clone()).or_default();
            let _ = usage.update(tool, &path, first);
            seen.insert(path);
            daily.today += usage.days.get(&today).copied().unwrap_or(0);
            // Unchanged files keep days that have since left the week.
            daily.week += usage
                .days
                .iter()
                .filter(|(day, _)| **day >= first)
                .map(|(_, n)| n)
                .sum::<u64>();
            for (id, item) in &usage.messages {
                if messages
                    .get(id)
                    .is_none_or(|old: &(i64, NaiveDate, u64)| item.0 >= old.0)
                {
                    messages.insert(id.clone(), *item);
                }
            }
        }
        for (_, date, tokens) in messages.into_values() {
            if date == today {
                daily.today += tokens
            }
            if date >= first {
                daily.week += tokens
            }
        }
        self.files.retain(|path, _| seen.contains(path));
        Some(daily)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn sample(
        tool: Tool,
        text: &str,
        check: impl FnOnce(&mut TokenIndex, &Path, &Path, DateTime<Local>),
    ) {
        let root =
            std::env::temp_dir().join(format!("widget-tokens-{:?}", std::thread::current().id()));
        let folder = root.join(if tool == Tool::Codex {
            "sessions"
        } else {
            "projects"
        });
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("sample.jsonl");
        fs::write(&file, text).unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 29, 12, 0, 0).unwrap();
        check(&mut TokenIndex::default(), &root, &file, now);
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn codex_today_and_last_seven_days() {
        let line = |day: i32, count: u64| {
            serde_json::json!({"timestamp":format!("2026-12-{day}T10:00:00+09:00"),"payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":count}}}}).to_string()
        };
        let data = [line(22, 40), line(23, 100), line(29, 135), line(29, 135)].join("\n") + "\n";
        sample(Tool::Codex, &data, |index, root, _, now| {
            assert_eq!(
                index.read(Tool::Codex, root, now),
                Some(Daily {
                    today: 35,
                    week: 95
                })
            );
            // The file has not changed, but the 23rd is now more than seven days ago.
            assert_eq!(
                index.read(Tool::Codex, root, now + Days::new(1)),
                Some(Daily { today: 0, week: 35 })
            );
        });
    }

    #[test]
    fn session_left_open_for_days() {
        let data = r#"{"timestamp":"2026-12-29T10:00:00+09:00","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":7}}}}"#.to_owned() + "\n";
        sample(Tool::Codex, &data, |index, root, file, now| {
            let opened = SystemTime::from(now) - std::time::Duration::from_secs(5 * 86400);
            let handle = fs::File::options().write(true).open(file).unwrap();
            handle.set_modified(opened).unwrap();
            assert_eq!(index.read(Tool::Codex, root, now).unwrap().today, 7);
        });
    }

    #[test]
    fn claude_duplicate_and_cache() {
        let line = |output| {
            serde_json::json!({"timestamp":"2026-12-29T10:00:00+09:00","type":"assistant","message":{"id":"a","usage":{"input_tokens":5,"cache_creation_input_tokens":2,"cache_read_input_tokens":4,"output_tokens":output}}}).to_string()
        };
        let data = [line(1), line(3)].join("\n") + "\n";
        sample(Tool::Claude, &data, |index, root, _, now| {
            assert_eq!(
                index.read(Tool::Claude, root, now),
                Some(Daily {
                    today: 14,
                    week: 14
                })
            );
        });
    }

    #[test]
    fn agy_calls_by_local_day() {
        let root = tempfile::tempdir().unwrap();
        let write = |chat: &str, name: &str, lines: &[String]| {
            let logs = root.path().join(chat).join(".system_generated/logs");
            fs::create_dir_all(logs.join(name).parent().unwrap()).unwrap();
            fs::write(logs.join(name), lines.join("\n") + "\n").unwrap();
        };
        let call = |time: &str, input: u64| {
            serde_json::json!({"type":"PLANNER_RESPONSE","created_at":time,"input_tokens":input,"output_tokens":20,"cache_read_tokens":300}).to_string()
        };
        let text = r#"{"type":"USER_INPUT","created_at":"2026-12-29T01:00:00Z","content":"\"input_tokens\": 5"}"#;
        let now = Local.with_ymd_and_hms(2026, 12, 29, 12, 0, 0).unwrap();
        let utc = |day: u32, hour: u32| {
            Local
                .with_ymd_and_hms(2026, 12, day, hour, 0, 0)
                .unwrap()
                .to_utc()
                .to_rfc3339()
        };
        let first = [
            call(&utc(22, 23), 1),
            call(&utc(23, 0), 2),
            text.into(),
            call(&utc(29, 0), 3),
        ];
        write("a", "transcript.jsonl", &first);
        write("b", "transcript.jsonl", &[call(&utc(29, 11), 4)]);
        // The same calls again, only longer. They must not count twice.
        write("a", "transcript_full.jsonl", &first);
        write("a", "chunks/transcript/00000000.jsonl", &first);
        let mut index = TokenIndex::default();
        for _ in 0..2 {
            assert_eq!(
                index.read(Tool::Agy, root.path(), now),
                Some(Daily {
                    today: 647,
                    week: 969
                })
            );
        }
        // A file that cannot be opened keeps its last count and does not hide the others.
        let _locked =
            std::os::windows::fs::OpenOptionsExt::share_mode(fs::File::options().read(true), 0)
                .open(
                    root.path()
                        .join("b/.system_generated/logs/transcript.jsonl"),
                )
                .unwrap();
        let today = |index: &mut TokenIndex| index.read(Tool::Agy, root.path(), now).unwrap().today;
        assert_eq!(today(&mut index), 647);
        assert_eq!(today(&mut TokenIndex::default()), 323);
    }

    #[test]
    fn partial_line_then_append() {
        use std::io::Write;
        let line = r#"{"type":"assistant","timestamp":"2026-12-29T10:00:00+09:00","message":{"id":"a","usage":{"input_tokens":9}}}"#;
        sample(
            Tool::Claude,
            &line[..line.len() - 1],
            |index, root, file, now| {
                assert_eq!(index.read(Tool::Claude, root, now).unwrap().today, 0);
                fs::OpenOptions::new()
                    .append(true)
                    .open(file)
                    .unwrap()
                    .write_all(b"}\n")
                    .unwrap();
                assert_eq!(index.read(Tool::Claude, root, now).unwrap().today, 9);
                assert_eq!(index.read(Tool::Claude, root, now).unwrap().today, 9);
                fs::write(file, "").unwrap();
                assert_eq!(index.read(Tool::Claude, root, now).unwrap().today, 0);
            },
        );
    }
}
