use crate::usage::model::{Limit, valid_limit};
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
pub(crate) struct Observed {
    pub(crate) at: i64,
    pub(crate) five: Option<Limit>,
    pub(crate) week: Option<Limit>,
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
    let old = read_limits(path, now);
    let new = (newer(old.0, five), newer(old.1, week));
    // A repeated value says nothing new, so it keeps the time it was first seen.
    if new == old {
        return Ok(());
    }
    store(path, now, new.0, new.1)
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
    read_since(path, now, 0).map_or((None, None), |o| (o.five, o.week))
}

/// What was stored after `after`, without the limits that have been reset since.
pub(crate) fn read_since(path: &Path, now: i64, after: i64) -> Option<Observed> {
    let mut data: Observed = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    if data.at > now || data.at <= after {
        return None;
    }
    let checked = |limit: Option<Limit>| limit.and_then(|v| valid_limit(v.used, v.reset_at, now));
    data.five = checked(data.five);
    data.week = checked(data.week);
    Some(data)
}

pub fn forward(
    cmd: &OsStr,
    args: &[OsString],
    input: &[u8],
    output: &mut impl Write,
) -> io::Result<i32> {
    run_command(Command::new(cmd).args(args), input, output)
}

/// Runs the original command in the shell Claude Code would have used for it.
/// `shell` is what `$BASH$PSHOME` became: bash itself, or the folder of PowerShell.
pub fn forward_managed(
    command: Option<&str>,
    shell: &OsStr,
    input: &[u8],
    output: &mut impl Write,
) -> io::Result<i32> {
    let Some(command) = command else { return Ok(0) };
    let mut path = PathBuf::from(shell);
    let flags: &[&str] = if path.is_dir() {
        path.push("pwsh.exe");
        if !path.is_file() {
            path.set_file_name("powershell.exe");
        }
        &["-NoProfile", "-Command"]
    } else {
        // MSYS_NO_PATHCONV leaves the path as bash sees it, inside the Git folder.
        if let Some(inner) = shell.to_str().and_then(|s| s.strip_prefix('/')) {
            let files = std::env::var_os("ProgramFiles").ok_or(io::ErrorKind::NotFound)?;
            path = PathBuf::from(files).join("Git").join(inner);
        }
        path.set_extension("exe");
        &["-c"]
    };
    run_command(Command::new(path).args(flags).arg(command), input, output)
}

fn run_command(command: &mut Command, input: &[u8], output: &mut impl Write) -> io::Result<i32> {
    let mut child = command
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
    fn repeated_value_keeps_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("limits.json");
        let save = |used: i64, now| {
            let input = format!(
                r#"{{"rate_limits":{{"five_hour":{{"used_percentage":{used},"resets_at":1000}}}}}}"#
            );
            save_limits(&path, input.as_bytes(), now).unwrap();
            read_since(&path, now, 0).unwrap().at
        };
        assert_eq!(
            [save(40, 1), save(40, 5), save(39, 6), save(41, 7)],
            [1, 1, 1, 7]
        );
    }
    #[test]
    fn forward_quoted_command() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("한글 이름.ps1");
        fs::write(
            &script,
            r#"param([string]$label)
if ($label -ne 'a b') { exit 11 }
[Console]::OpenStandardInput().CopyTo([Console]::OpenStandardOutput())
exit 7
"#,
        )
        .unwrap();
        let command = format!(r#"& "{}" "a b"; exit $LASTEXITCODE"#, script.display());
        let command = format!("Set-ExecutionPolicy -Scope Process Bypass; {command}");
        let shell = std::env::var_os("SystemRoot").unwrap();
        let shell = Path::new(&shell).join("System32/WindowsPowerShell/v1.0");
        let mut output = Vec::new();
        let exit = forward_managed(Some(&command), shell.as_os_str(), SAMPLE, &mut output).unwrap();
        assert_eq!(exit, 7);
        assert_eq!(output, SAMPLE);
    }

    #[test]
    fn managed_without_previous() {
        let mut output = Vec::new();
        assert_eq!(
            forward_managed(None, OsStr::new(""), SAMPLE, &mut output).unwrap(),
            0
        );
        assert!(output.is_empty());
    }

    #[test]
    fn legacy_forward() {
        let mut output = Vec::new();
        let cmd = OsString::from("powershell.exe");
        let args = [
            "-NoProfile",
            "-Command",
            "[Console]::OpenStandardInput().CopyTo([Console]::OpenStandardOutput())",
        ]
        .map(OsString::from);
        assert_eq!(forward(&cmd, &args, SAMPLE, &mut output).unwrap(), 0);
        assert_eq!(output, SAMPLE);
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
