use crate::model::{Limit, valid_limit};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Serialize, Deserialize)]
struct Observed {
    at: i64,
    five: Option<Limit>,
    week: Option<Limit>,
}

pub fn location() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("widget_ai")
            .join("claude-limits.json"),
    )
}

pub fn parse_limits(input: &[u8], now: i64) -> (Option<Limit>, Option<Limit>) {
    let Ok(value) = serde_json::from_slice::<Value>(input) else {
        return (None, None);
    };
    let read = |key: &str| {
        let data = &value["rate_limits"][key];
        valid_limit(
            data["used_percentage"].as_f64()?,
            Some(data["resets_at"].as_i64()?),
            now,
        )
    };
    (read("five_hour"), read("seven_day"))
}

pub fn save_limits(path: &Path, input: &[u8], now: i64) -> io::Result<()> {
    let (five, week) = parse_limits(input, now);
    if five.is_none() && week.is_none() {
        return Ok(());
    }
    let (old_five, old_week) = read_limits(path, now);
    store(path, now, newer(old_five, five), newer(old_week, week))
}

/// An idle session may repeat an old value. Usage only grows until the window resets.
fn newer(old: Option<Limit>, new: Option<Limit>) -> Option<Limit> {
    let (Some(a), Some(b)) = (old, new) else {
        return new.or(old);
    };
    let ahead = a.reset_at.unwrap_or(0) - b.reset_at.unwrap_or(0);
    // The two sources may round the same reset time differently.
    if ahead > 120 || (ahead.abs() <= 120 && a.used > b.used) {
        old
    } else {
        new
    }
}

pub fn store(path: &Path, now: i64, five: Option<Limit>, week: Option<Limit>) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(
        &mut temp,
        &Observed {
            at: now,
            five,
            week,
        },
    )?;
    temp.persist(path)?;
    Ok(())
}

pub fn read_limits(path: &Path, now: i64) -> (Option<Limit>, Option<Limit>) {
    read_since(path, now, 0)
}
pub(crate) fn read_since(path: &Path, now: i64, after: i64) -> (Option<Limit>, Option<Limit>) {
    let Some(data) = fs::read(path)
        .ok()
        .and_then(|s| serde_json::from_slice::<Observed>(&s).ok())
    else {
        return (None, None);
    };
    if data.at > now || data.at <= after {
        return (None, None);
    }
    let checked = |limit: Option<Limit>| limit.and_then(|v| valid_limit(v.used, v.reset_at, now));
    (checked(data.five), checked(data.week))
}

pub fn forward(
    cmd: &OsStr,
    args: &[OsString],
    input: &[u8],
    output: &mut impl Write,
) -> io::Result<i32> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let result = std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(input));
        let mut stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        io::copy(&mut stdout, output)?;
        writer.join().map_err(|_| io::ErrorKind::BrokenPipe)??;
        Ok::<_, io::Error>(())
    });
    let status = child.wait()?;
    result?;
    Ok(status.code().unwrap_or(1))
}
#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE:&[u8]=br#"{"session_id":"private-test","rate_limits":{"five_hour":{"used_percentage":1,"resets_at":100},"seven_day":{"used_percentage":0,"resets_at":200}}}"#;
    #[test]
    fn before_first_response() {
        assert_eq!(parse_limits(b"{}", 1), (None, None));
        assert_eq!(parse_limits(b"bad", 1), (None, None));
    }
    #[test]
    fn team_windows() {
        let (a, b) = parse_limits(SAMPLE, 1);
        assert_eq!(a.unwrap().used, 1.);
        assert_eq!(b.unwrap().used, 0.);
        assert_eq!(b.unwrap().reset_at, Some(200));
        assert_eq!(parse_limits(SAMPLE, 100).0, None);
    }
    #[test]
    fn expired_or_corrupt() {
        let dir =
            std::env::temp_dir().join(format!("widget-test-{:?}", std::thread::current().id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("limits.json");
        save_limits(&path, SAMPLE, 1).unwrap();
        assert_eq!(read_limits(&path, 101).0, None);
        assert_eq!(read_limits(&path, 101).1.unwrap().used, 0.);
        assert!(!fs::read_to_string(&path).unwrap().contains("private-test"));
        save_limits(&path, b"{}", 2).unwrap();
        assert_eq!(read_limits(&path, 2).0.unwrap().used, 1.);
        fs::write(&path, "bad").unwrap();
        assert_eq!(read_limits(&path, 1), (None, None));
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn idle_session_keeps_newer_value() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("limits.json");
        let limit = |used, reset| {
            Some(Limit {
                used,
                reset_at: Some(reset),
            })
        };
        let input = |used: i64, reset: i64| {
            format!(
                r#"{{"rate_limits":{{"five_hour":{{"used_percentage":{used},"resets_at":{reset}}}}}}}"#
            )
        };
        store(&path, 1, limit(40., 1000), limit(5., 9000)).unwrap();
        save_limits(&path, input(10, 1030).as_bytes(), 2).unwrap();
        assert_eq!(read_limits(&path, 2), (limit(40., 1000), limit(5., 9000)));
        save_limits(&path, input(41, 1000).as_bytes(), 3).unwrap();
        assert_eq!(read_limits(&path, 3).0, limit(41., 1000));
        save_limits(&path, input(2, 19000).as_bytes(), 4).unwrap();
        assert_eq!(read_limits(&path, 4).0, limit(2., 19000));
        store(&path, 5, limit(1., 1000), None).unwrap();
        assert_eq!(read_limits(&path, 5), (limit(1., 1000), None));
    }
    #[test]
    fn preserve_statusline() {
        let cmd = std::ffi::OsString::from("powershell.exe");
        let args = [
            "-NoProfile",
            "-Command",
            "[Console]::OpenStandardInput().CopyTo([Console]::OpenStandardOutput())",
        ]
        .map(std::ffi::OsString::from);
        let mut stdout = Vec::new();
        let input = b"sample\r\n";
        let code = forward(&cmd, &args, input, &mut stdout).unwrap();
        assert_eq!(code, 0);
        assert_eq!(stdout, input);
    }
}
