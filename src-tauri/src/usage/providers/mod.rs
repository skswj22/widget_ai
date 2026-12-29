mod agy;
mod claude;
mod codex;
use crate::usage::model::{Limit, Reading, Tool, mask_email};
use chrono::{DateTime, FixedOffset};
use serde_json::Value;
use std::{
    ffi::OsStr,
    fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

type Windows = (Option<Limit>, Option<Limit>);

struct Identity {
    email: Option<String>,
    plan: Option<String>,
    account: String,
}

fn identity(email: &str, plan: Option<&str>) -> Option<Identity> {
    let masked = mask_email(email)?;
    let plan = plan.filter(|s| !s.is_empty()).map(|s| {
        let mut chars = s.chars();
        chars.next().unwrap().to_uppercase().collect::<String>() + chars.as_str()
    });
    Some(Identity {
        email: Some(masked),
        plan,
        account: email.to_ascii_lowercase(),
    })
}

const TIMEOUT: Duration = Duration::from_secs(30);

/// Windows starts only `.exe` files by their bare name, but npm installs `.cmd` files.
fn find_program(name: &str, path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| ["exe", "cmd"].map(|kind| dir.join(format!("{name}.{kind}"))))
        .find(|file| file.is_file())
}

pub fn installed(tool: Tool) -> bool {
    std::env::var_os("PATH").is_some_and(|path| find_program(tool.program(), &path).is_some())
}

fn query(program: &str, args: &[&str], input: Option<&str>) -> Option<String> {
    let program = find_program(program, &std::env::var_os("PATH")?)?;
    run(&program, args, input)
}

/// With `input`, talks JSON-RPC and returns the replies to requests 2 and 3, one per line.
fn run(program: &Path, args: &[&str], input: Option<&str>) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .creation_flags(0x08000000)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take();
    let stdout = child.stdout.take()?;
    let is_rpc = input.is_some();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let mut replies = 0;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if is_rpc {
                let reply = serde_json::from_str::<Value>(&line)
                    .is_ok_and(|v| v["id"] == 2 || v["id"] == 3);
                if !reply {
                    continue;
                }
                replies += 1;
            }
            text.push_str(&line);
            text.push('\n');
            if replies == 2 {
                break;
            }
        }
        let _ = tx.send(text);
    });
    let start = Instant::now();
    let result = (|| {
        if let Some(input) = input {
            stdin.as_mut()?.write_all(input.as_bytes()).ok()?;
        }
        let output = rx.recv_timeout(TIMEOUT).ok()?;
        drop(stdin.take());
        while start.elapsed() < TIMEOUT {
            if let Some(status) = child.try_wait().ok()? {
                return status.success().then_some(output);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        None
    })();
    if result.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

fn json(program: &str, args: &[&str]) -> Option<Value> {
    serde_json::from_str(&query(program, args, None)?).ok()
}

pub fn collect(tool: Tool, now: i64) -> Reading {
    collect_with_identity(tool, now).0
}
pub(crate) fn collect_with_identity(tool: Tool, now: i64) -> (Reading, Option<u64>) {
    let mut key = None;
    let mut reading = Reading::empty(tool);
    let mut live = None;
    let account = match tool {
        Tool::Codex => {
            let (account, limits) = codex::account(now);
            live = limits;
            account
        }
        Tool::Claude => claude::account(),
        Tool::Agy => agy::account(),
    };
    if let Some(account) = account {
        reading.email = account.email;
        reading.plan = account.plan;
        key = Some(std::hash::BuildHasher::hash_one(
            &std::hash::BuildHasherDefault::<std::collections::hash_map::DefaultHasher>::new(),
            &account.account,
        ));
    }
    (reading.five, reading.week) = match tool {
        Tool::Codex => live.unwrap_or_else(|| codex::recent(now)),
        Tool::Claude => crate::claude::statusline::location()
            .map(|path| {
                claude::refresh(&path);
                crate::claude::statusline::read_limits(&path, chrono::Utc::now().timestamp())
            })
            .unwrap_or_default(),
        Tool::Agy => json("agy", &["usage", "--json"])
            .map(|data| agy::limits(&data, now))
            .unwrap_or_default(),
    };
    (reading, key)
}
pub(crate) fn jsonl_files(dir: &Path, files: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                jsonl_files(&path, files)
            } else if path.extension().is_some_and(|e| e == "jsonl") {
                files.push(path)
            }
        }
    }
}

/// Time of the last record in a session file. The modified time is no substitute: Windows leaves
/// it stale for as long as the session keeps the file open.
pub(crate) fn last_event(path: &Path) -> Option<DateTime<FixedOffset>> {
    let mut file = fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let mut window = 64 * 1024;
    loop {
        let start = length.saturating_sub(window);
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut tail = Vec::new();
        Read::by_ref(&mut file)
            .take(window)
            .read_to_end(&mut tail)
            .ok()?;
        let found = tail.rsplit(|byte| *byte == b'\n').find_map(|line| {
            let event: Value = serde_json::from_slice(line).ok()?;
            DateTime::parse_from_rfc3339(event["timestamp"].as_str()?).ok()
        });
        if found.is_some() || start == 0 {
            return found;
        }
        window *= 8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_exe_before_cmd() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        for file in [
            a.join("codex"),
            a.join("codex.cmd"),
            b.join("codex.exe"),
            b.join("codex.cmd"),
        ] {
            fs::write(file, "").unwrap();
        }
        let find =
            |name, dirs: &[&PathBuf]| find_program(name, &std::env::join_paths(dirs).unwrap());
        assert_eq!(find("codex", &[&a]), Some(a.join("codex.cmd")));
        assert_eq!(find("codex", &[&b, &a]), Some(b.join("codex.exe")));
        assert_eq!(find("agy", &[&a, &b]), None);
    }

    // npm installs only codex.cmd, which Windows does not start by its bare name.
    #[test]
    fn runs_cmd_program() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("echo.cmd");
        fs::write(&program, "@echo off\r\necho {\"ok\":1}\r\n").unwrap();
        let output = run(&program, &["usage", "--json"], None).unwrap();
        assert_eq!(output.trim(), r#"{"ok":1}"#);
    }

    #[test]
    fn agy_gemini_only() {
        let data = serde_json::json!({"command":{"data":{"groups":[
            {"name":"Claude and GPT models","buckets":[{"window":"5h","remaining_fraction":0.2}]},
            {"name":"Gemini Models","buckets":[{"window":"5h","remaining_fraction":1.0},{"window":"weekly","remaining_fraction":0.72}]}
        ]}}});
        let (five, week) = agy::limits(&data, 10);
        assert_eq!(five.unwrap().used, 0.);
        assert!((week.unwrap().used - 28.).abs() < 0.001);
        assert!(agy::limits(&serde_json::Value::Null, 10).0.is_none());
    }

    #[test]
    fn claude_identity() {
        let data = serde_json::json!({"loggedIn":true,"subscriptionType":"team","email":"sample@example.com"});
        let identity = claude::identity(&data).unwrap();
        assert_eq!(identity.plan.as_deref(), Some("Team"));
        assert_eq!(identity.email.as_deref(), Some("sam***@example.com"));
        assert!(claude::identity(&serde_json::Value::Null).is_none());
    }

    #[test]
    fn claude_usage_text() {
        use chrono::TimeZone;
        let at = |y, m, d, h, min| {
            chrono::Local
                .with_ymd_and_hms(y, m, d, h, min, 0)
                .unwrap()
                .timestamp()
        };
        let now = at(2026, 12, 29, 13, 20);
        let reply = |turns: i64, text: &str| serde_json::json!({"num_turns":turns,"is_error":false,"result":text});
        let text = "Using your subscription\n\nCurrent session: 11% used · 2h 58m of 5h · resets Dec 29, 3:20pm (Asia/Seoul)\nCurrent week (all models): 2.5% used · day 1 of 7 · resets Jan 4, 2027, 9pm (Asia/Seoul)\nCurrent week (Opus): 90% used\n\nLast 24h\n  93%  Start fresh";
        let (five, week) = claude::limits(&reply(0, text), now).unwrap();
        let limit = |used, reset| {
            Some(Limit {
                used,
                reset_at: Some(reset),
            })
        };
        assert_eq!(five, limit(11., at(2026, 12, 29, 15, 20)));
        assert_eq!(week, limit(2.5, at(2027, 1, 4, 21, 0)));
        // A date without a year means the next one.
        let text = "Current session: 0% used · resets Jan 1, 12:05am (Asia/Seoul)";
        let (five, week) = claude::limits(&reply(0, text), now).unwrap();
        assert_eq!(five, limit(0., at(2027, 1, 1, 0, 5)));
        assert_eq!(week, None);
        assert!(claude::limits(&reply(0, "Unknown command"), now).is_none());
    }

    #[test]
    fn codex_live() {
        let replies = r#"{"id":3,"result":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":100,"windowDurationMins":300,"resetsAt":50},"secondary":{"usedPercent":16,"windowDurationMins":10080,"resetsAt":90}}}}
{"id":2,"result":{"account":{"email":"sample@example.com","planType":"plus"}}}"#;
        let (account, limits) = codex::replies(replies, 10);
        assert_eq!(account.unwrap().plan.as_deref(), Some("Plus"));
        let (five, week) = limits.unwrap();
        assert_eq!(five.unwrap().used, 100.);
        assert_eq!(week.unwrap().reset_at, Some(90));
        // Offline or signed out: keep using the session files.
        let (account, limits) = codex::replies(r#"{"id":3,"error":{"code":1}}"#, 10);
        assert!(account.is_none() && limits.is_none());
    }

    #[test]
    fn codex_latest() {
        let events = r#"{"timestamp":"2026-12-29T00:00:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"window_minutes":300,"used_percent":12}}}}
{"timestamp":"2026-12-29T00:02:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"other","primary":{"window_minutes":300,"used_percent":90}}}}
{"timestamp":"2026-12-29T00:01:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"window_minutes":300,"used_percent":34},"secondary":{"window_minutes":10080,"used_percent":18}}}}"#;
        let (five, week) = codex::limits(events.lines(), 10);
        assert_eq!(five.unwrap().used, 34.);
        assert_eq!(week.unwrap().used, 18.);
    }

    // Windows leaves the modified time stale while a running session keeps its file open.
    #[test]
    fn open_session_wins_over_newer_file() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, time: &str, used: i64, age: u64| {
            let path = dir.path().join(name);
            let event = format!(
                r#"{{"timestamp":"{time}","payload":{{"type":"token_count","rate_limits":{{"limit_id":"codex","primary":{{"window_minutes":300,"used_percent":{used}}}}}}}}}"#
            );
            // A long record without a time must not hide the event before it.
            fs::write(
                &path,
                format!("{event}\n{{\"data\":\"{}\"}}\n", "x".repeat(100_000)),
            )
            .unwrap();
            let modified = std::time::SystemTime::now() - Duration::from_secs(age);
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(modified)
                .unwrap();
            path
        };
        let open = write("open.jsonl", "2026-12-29T02:56:00Z", 100, 9000);
        let fork = write("fork.jsonl", "2026-12-29T02:06:00Z", 39, 0);
        assert_eq!(codex::newest(vec![fork, open], 10).0.unwrap().used, 100.);
    }
}
