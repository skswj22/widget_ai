//! Claude Code runs the status line through Git Bash, or PowerShell when Git Bash is absent.
//! The linked command has to behave like the original one in both.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use widget_ai_lib::claude::link::{LinkPaths, LinkState, set_enabled};

const BASH: &str = r"C:\Program Files\Git\usr\bin\bash.exe";
const INPUT: &[u8] = br#"{"model":"a b"}"#;

fn run(shell: &str, command: &str, home: &Path) -> Output {
    let flags: &[&str] = if shell == BASH {
        &["-c"]
    } else {
        &["-NoProfile", "-Command"]
    };
    let mut child = Command::new(shell)
        .args(flags)
        .arg(command)
        .env("LOCALAPPDATA", home.join("local"))
        .env("CLAUDE_CONFIG_DIR", home.join("claude"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(INPUT).unwrap();
    child.wait_with_output().unwrap()
}

fn same_as_original(shell: &str, folder: &str, original: &str, prefix: &str) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let paths = LinkPaths {
        settings: home.join("claude/settings.json"),
        helper: home.join(folder).join("widget-statusline.exe"),
        metadata: home.join("local/widget_ai/claude-link.json"),
    };
    fs::create_dir_all(home.join("claude")).unwrap();
    fs::create_dir_all(paths.helper.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_widget-statusline"), &paths.helper).unwrap();
    let settings = json!({"statusLine":{"type":"command","command":original}});
    fs::write(&paths.settings, settings.to_string()).unwrap();
    assert_eq!(set_enabled(&paths, true).unwrap(), LinkState::Managed);
    let linked: Value = serde_json::from_slice(&fs::read(&paths.settings).unwrap()).unwrap();
    let linked = linked["statusLine"]["command"].as_str().unwrap().to_owned();
    assert_ne!(linked, original);

    let expected = run(shell, original, home);
    let actual = run(shell, &format!("{prefix}{linked}"), home);
    assert!(!expected.stdout.is_empty(), "{original}");
    assert_eq!(
        String::from_utf8_lossy(&actual.stdout),
        String::from_utf8_lossy(&expected.stdout),
        "{shell}: {linked}\n{}",
        String::from_utf8_lossy(&actual.stderr)
    );
    assert_eq!(actual.status.code(), expected.status.code());
}

#[test]
fn git_bash_status_line() {
    if !Path::new(BASH).exists() {
        eprintln!("Git Bash가 없어 건너뜁니다");
        return;
    }
    let original = r#"input=$(cat); echo '한글' "$input" ~ | tr a-c A-C && exit 7"#;
    same_as_original(BASH, "plain", original, "");
    same_as_original(BASH, "공백 있는 폴더", original, "");
    same_as_original(BASH, "plain", original, "export MSYS_NO_PATHCONV=1; ");
}

#[test]
fn powershell_status_line() {
    let original = r#"$x = $input | Out-String; Write-Output "got $($x.Trim())" 'c d'; exit 7"#;
    same_as_original("powershell.exe", "plain", original, "");
    same_as_original("powershell.exe", "공백 있는 폴더", original, "");
}

#[test]
fn pwsh_status_line() {
    if Command::new("pwsh.exe").arg("-Version").output().is_err() {
        eprintln!("PowerShell 7이 없어 건너뜁니다");
        return;
    }
    same_as_original("pwsh.exe", "plain", r#"Write-Output "a b" && exit 7"#, "");
}
