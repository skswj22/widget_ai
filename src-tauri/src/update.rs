//! Looks for a newer release on GitHub, and installs it when the user asks for that.
use crate::ui::modes;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};

const LATEST: &str = "https://api.github.com/repos/skswj22/widget_ai/releases/latest";
const FILES: &str = "https://github.com/skswj22/widget_ai/releases/download/";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Release {
    version: String,
    url: String,
    sha256: String,
}

/// The newer release, once one is known.
#[derive(Default)]
pub struct Found(Mutex<Option<Release>>);
impl Found {
    pub fn version(&self) -> Option<String> {
        self.0.lock().unwrap().as_ref().map(|r| r.version.clone())
    }
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// `None` when the reply makes no sense, `Some(None)` when there is nothing newer.
fn newer(reply: &Value, current: &str) -> Option<Option<Release>> {
    let version = reply["tag_name"].as_str()?.strip_prefix('v')?;
    if numbers(version)? <= numbers(current)? {
        return Some(None);
    }
    let name = format!("widget_ai_{version}_x64-setup.exe");
    let file = reply["assets"]
        .as_array()?
        .iter()
        .find(|file| file["name"] == *name)?;
    let sha256 = file["digest"].as_str()?.strip_prefix("sha256:")?;
    Some(Some(Release {
        url: format!("{FILES}v{version}/{name}"),
        version: version.into(),
        sha256: sha256.to_ascii_lowercase(),
    }))
}

fn sha256(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Windows 11 comes with curl, which also follows the proxy variables and system certificates.
fn curl(url: &str, seconds: &str) -> Option<Vec<u8>> {
    let program = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32/curl.exe");
    let output = Command::new(program)
        .args(["-fsSL", "--proto-redir", "=https", "--max-time", seconds])
        .arg(url)
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

fn check(app: &AppHandle) -> Option<Option<String>> {
    let reply = serde_json::from_slice(&curl(LATEST, "20")?).ok()?;
    let release = newer(&reply, env!("CARGO_PKG_VERSION"))?;
    let version = release.as_ref().map(|r| r.version.clone());
    *app.state::<Found>().0.lock().unwrap() = release;
    let _ = app.emit("update-found", &version);
    Some(version)
}

/// Asks at the start and once a day. After a failure, such as no network yet, in an hour.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            let hours = if check(&app).is_some() { 24 } else { 1 };
            std::thread::sleep(Duration::from_secs(hours * 3600));
        }
    });
}

#[tauri::command(async)]
pub fn check_update(app: AppHandle) -> Result<Option<String>, &'static str> {
    check(&app).ok_or("no usable answer from GitHub")
}

/// Quits when the installer has started. The installer opens the new version.
#[tauri::command(async)]
pub fn install_update(app: AppHandle, found: State<'_, Found>) -> Result<(), &'static str> {
    let release = found
        .0
        .lock()
        .unwrap()
        .clone()
        .ok_or("nothing to install")?;
    let data = curl(&release.url, "300").ok_or("download failed")?;
    if sha256(&data) != release.sha256 {
        return Err("wrong checksum");
    }
    // Always the same name, so old installers do not pile up.
    let folder = std::env::temp_dir();
    let setup = folder.join("widget_ai-setup.exe");
    fs::write(&setup, data).map_err(|_| "cannot save the installer")?;
    Command::new(setup)
        .args(["/S", "/NS", "/R"])
        .current_dir(folder)
        .spawn()
        .map_err(|_| "cannot start the installer")?;
    modes::on_menu(&app, "quit");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_newer_releases_count() {
        let reply = |version: &str| {
            json!({"tag_name": format!("v{version}"), "assets": [
                {"name": "notes.txt", "digest": "sha256:00"},
                {"name": format!("widget_ai_{version}_x64-setup.exe"), "digest": "sha256:AB12"}
            ]})
        };
        for old in ["1.9.0", "1.8.7", "0.10.0"] {
            assert_eq!(newer(&reply(old), "1.9.0"), Some(None));
        }
        let found = newer(&reply("1.10.0"), "1.9.0").unwrap().unwrap();
        assert_eq!(found.version, "1.10.0");
        assert_eq!(
            found.url,
            "https://github.com/skswj22/widget_ai/releases/download/v1.10.0/widget_ai_1.10.0_x64-setup.exe"
        );
        assert_eq!(found.sha256, "ab12");
    }

    #[test]
    fn unusable_replies_fail() {
        let name = "widget_ai_2.0.0_x64-setup.exe";
        for reply in [
            json!({"message": "API rate limit exceeded"}),
            json!({"tag_name": "v2.0.0/../x", "assets": []}),
            json!({"tag_name": "v2.0.0", "assets": []}),
            // Without a checksum the file cannot be trusted.
            json!({"tag_name": "v2.0.0", "assets": [{"name": name, "digest": null}]}),
        ] {
            assert_eq!(newer(&reply, "1.0.0"), None, "{reply}");
        }
    }

    #[test]
    fn checksum_matches_known_value() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
