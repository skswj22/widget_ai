use super::{Identity, Windows, json};
use crate::{
    claude::statusline,
    usage::model::{Limit, valid_limit},
};
use chrono::{Datelike, Local, NaiveDate, NaiveTime, TimeZone};
use serde_json::Value;
use std::{
    path::Path,
    sync::atomic::{AtomicI64, Ordering},
};

// Claude's usage service refuses clients that ask too often, so wait longer after a failure.
const RETRY: i64 = 300;
static NEXT: AtomicI64 = AtomicI64::new(0);

/// The wait after a failure, as the refresh button sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pause {
    None,
    Ended,
    Holding,
}

fn pause(next: i64, now: i64) -> Pause {
    if next <= now {
        Pause::None
    } else if next - now <= RETRY - 60 {
        Pause::Ended
    } else {
        Pause::Holding
    }
}

/// Lets the next query ask again, at the earliest a minute after the failure. That is no more
/// often than usual.
pub(crate) fn end_pause() -> Pause {
    let next = NEXT.load(Ordering::Relaxed);
    let found = pause(next, chrono::Utc::now().timestamp());
    if found == Pause::Ended {
        let _ = NEXT.compare_exchange(next, 0, Ordering::Relaxed, Ordering::Relaxed);
    }
    found
}

pub(super) fn identity(data: &Value) -> Option<Identity> {
    if data["loggedIn"] != true {
        return None;
    }
    super::identity(data["email"].as_str()?, data["subscriptionType"].as_str())
}

pub(super) fn account() -> Option<Identity> {
    identity(&json("claude", &["auth", "status", "--json"])?)
}

/// Asks for the account's limits with the local /usage command, which includes other devices.
/// On failure the last values from the status line stay in place and it returns false.
pub(super) fn refresh(path: &Path) -> bool {
    let now = chrono::Utc::now().timestamp();
    if now < NEXT.load(Ordering::Relaxed) {
        return false;
    }
    // Without user settings no hooks or plugins start. The model and tool limits only matter if
    // the command were ever taken for a prompt.
    let reply = json(
        "claude",
        &[
            "-p",
            "/usage",
            "--output-format",
            "json",
            "--no-session-persistence",
            "--setting-sources",
            "",
            "--strict-mcp-config",
            "--model",
            "haiku",
            "--tools",
            "",
        ],
    );
    if reply.as_ref().is_some_and(|r| r["num_turns"] != 0) {
        // It reached the model and spent usage. Never ask again in this run.
        NEXT.store(i64::MAX, Ordering::Relaxed);
        return false;
    }
    let now = chrono::Utc::now().timestamp();
    match reply.and_then(|r| limits(&r, now)) {
        Some((five, week)) => statusline::store(path, now, five, week).is_ok(),
        None => {
            NEXT.store(now + RETRY, Ordering::Relaxed);
            false
        }
    }
}

pub(super) fn limits(reply: &Value, now: i64) -> Option<Windows> {
    let text = reply["result"].as_str()?;
    let read = |name: &str| -> Option<Limit> {
        let line = text.lines().find_map(|l| l.trim().strip_prefix(name))?;
        let used = line.split_once('%')?.0.trim().parse().ok()?;
        let reset = line
            .split_once("resets ")
            .and_then(|(_, rest)| reset_time(rest.split(" (").next()?, now));
        valid_limit(used, reset, now)
    };
    let found = (read("Current session:"), read("Current week (all models):"));
    (found.0.is_some() || found.1.is_some()).then_some(found)
}

/// "Dec 29, 3:20pm", "Jan 4, 2027, 9pm" or "3:20pm", in the PC's time zone.
fn reset_time(text: &str, now: i64) -> Option<i64> {
    let parts: Vec<_> = text.split(',').map(str::trim).collect();
    let (clock, date) = parts.split_last()?;
    let clock = if clock.contains(':') {
        clock.to_string()
    } else {
        clock.replace("am", ":00am").replace("pm", ":00pm")
    };
    let clock = NaiveTime::parse_from_str(&clock, "%I:%M%p").ok()?;
    let today = Local.timestamp_opt(now, 0).single()?.date_naive();
    let stamp = |day: NaiveDate| {
        Some(
            Local
                .from_local_datetime(&day.and_time(clock))
                .earliest()?
                .timestamp(),
        )
    };
    let day =
        |year: &str| NaiveDate::parse_from_str(&format!("{} {year}", date[0]), "%b %d %Y").ok();
    match date {
        [] => stamp(today)
            .filter(|t| *t > now)
            .or_else(|| stamp(today.succ_opt()?)),
        [_, year] => stamp(day(year)?),
        [_] => stamp(day(&today.year().to_string())?)
            .filter(|t| *t > now)
            .or_else(|| stamp(day(&(today.year() + 1).to_string())?)),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_after_failure() {
        // It failed at 1000.
        assert_eq!(pause(1300, 1059), Pause::Holding);
        assert_eq!(pause(1300, 1060), Pause::Ended);
        assert_eq!(pause(1300, 1300), Pause::None);
        assert_eq!(pause(0, 1060), Pause::None);
        // It once spent usage and must never be asked again.
        assert_eq!(pause(i64::MAX, 1060), Pause::Holding);
    }
}
