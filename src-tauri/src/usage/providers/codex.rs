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

pub(super) fn recent(now: i64) -> Windows {
    let Some(home) = std::env::var_os("USERPROFILE") else {
        return (None, None);
    };
    let root = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(&home).join(".codex"));
    let mut files = Vec::new();
    super::jsonl_files(&root.join("sessions"), &mut files);
    newest(files, now)
}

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
