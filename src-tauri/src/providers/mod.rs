mod agy;
mod claude;
mod codex;
use crate::model::{Limit, Reading, Tool, mask_email};
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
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

fn query(program: &str, args: &[&str], input: Option<&str>) -> Option<String> {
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
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if is_rpc
                && serde_json::from_str::<Value>(&line)
                    .ok()
                    .is_some_and(|v| v["id"] == 2)
            {
                let _ = tx.send(line);
                return;
            }
            text.push_str(&line);
            text.push('\n');
        }
        let _ = tx.send(text);
    });
    let start = Instant::now();
    let result = (|| {
        if let Some(input) = input {
            stdin.as_mut()?.write_all(input.as_bytes()).ok()?;
        }
        let output = rx.recv_timeout(Duration::from_secs(12)).ok()?;
        drop(stdin.take());
        while start.elapsed() < Duration::from_secs(12) {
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
    let account = match tool {
        Tool::Codex => codex::account(),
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
        Tool::Codex => codex::recent(now),
        Tool::Claude => crate::statusline::location()
            .map(|p| crate::statusline::read_limits(&p, now))
            .unwrap_or_default(),
        Tool::Agy => json("agy", &["usage", "--json"])
            .map(|data| agy::limits(&data, now))
            .unwrap_or_default(),
    };
    (reading, key)
}
#[cfg(test)]
mod tests {
    use super::*;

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
    fn codex_latest() {
        let events = r#"{"timestamp":"2026-12-29T00:00:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"window_minutes":300,"used_percent":12}}}}
{"timestamp":"2026-12-29T00:02:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"other","primary":{"window_minutes":300,"used_percent":90}}}}
{"timestamp":"2026-12-29T00:01:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"window_minutes":300,"used_percent":34},"secondary":{"window_minutes":10080,"used_percent":18}}}}"#;
        let (five, week) = codex::limits(events.lines(), 10);
        assert_eq!(five.unwrap().used, 34.);
        assert_eq!(week.unwrap().used, 18.);
    }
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
