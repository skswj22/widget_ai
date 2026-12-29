use super::{Identity, Windows, identity, query};
use crate::model::valid_limit;
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

pub(super) fn account() -> Option<Identity> {
    let input = concat!(
        r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"widget_ai","version":"0.1.0"}}}"#,
        "\n",
        r#"{"method":"initialized"}"#,
        "\n",
        r#"{"id":2,"method":"account/read","params":{"refreshToken":false}}"#,
        "\n"
    );
    let response = query("codex", &["app-server"], Some(input))?;
    let data: Value = serde_json::from_str(&response).ok()?;
    let account = &data["result"]["account"];
    identity(account["email"].as_str()?, account["planType"].as_str())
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

fn windows(data: &Value, now: i64) -> Windows {
    let get = |minutes: i64| {
        let window = [&data["primary"], &data["secondary"]]
            .into_iter()
            .find(|item| item["window_minutes"].as_i64() == Some(minutes))?;
        valid_limit(
            window["used_percent"].as_f64()?,
            window["resets_at"].as_i64(),
            now,
        )
    };
    (get(300), get(10080))
}

#[cfg(test)]
pub(super) fn limits<'a>(lines: impl Iterator<Item = &'a str>, now: i64) -> Windows {
    latest(lines)
        .map(|(_, data)| windows(&data, now))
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
    best.map(|(_, data)| windows(&data, now))
        .unwrap_or_default()
}
