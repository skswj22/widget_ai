use super::{Identity, Windows, identity, query};
use crate::usage::model::valid_limit;
use serde_json::Value;

pub(super) fn account() -> Option<Identity> {
    let status = query("agy", &["login", "--status"], None)?;
    identity(status.split_whitespace().find(|s| s.contains('@'))?, None)
}

/// `None` when the reply holds no limit at all.
pub(super) fn limits(data: &Value, now: i64) -> Option<Windows> {
    let groups = data["command"]["data"]["groups"].as_array()?;
    let group = groups.iter().find(|g| g["name"] == "Gemini Models")?;
    let get = |window: &str| {
        let bucket = group["buckets"]
            .as_array()?
            .iter()
            .find(|b| b["window"] == window)?;
        let remaining = bucket["remaining_fraction"].as_f64()?;
        let reset = bucket["reset_time"]
            .as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|t| t.timestamp());
        valid_limit((1. - remaining) * 100., reset, now)
    };
    let found = (get("5h"), get("weekly"));
    (found.0.is_some() || found.1.is_some()).then_some(found)
}
