use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum LinkState {
    Off,
    Managed,
    Legacy,
    Conflict,
}

pub struct LinkPaths {
    pub settings: PathBuf,
    pub helper: PathBuf,
    pub metadata: PathBuf,
}

impl LinkPaths {
    pub fn current() -> io::Result<Self> {
        let home = std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".claude")))
            .ok_or(io::ErrorKind::NotFound)?;
        let app_data = std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?;
        Ok(Self {
            settings: home.join("settings.json"),
            helper: std::env::current_exe()?.with_file_name("widget-statusline.exe"),
            metadata: PathBuf::from(app_data)
                .join("widget_ai")
                .join("claude-link.json"),
        }
        .follow_link())
    }

    /// A link made in another settings folder is still the one to show and restore.
    fn follow_link(mut self) -> Self {
        if let Ok(Some(link)) = read_link(&self)
            && let Ok(raw) = read_optional(&link.settings)
            && parse_settings(raw.as_deref()).is_ok_and(|v| link.owns(&v))
        {
            self.settings = link.settings;
        }
        self
    }

    /// Claude Code runs this in Git Bash, or in PowerShell without it. A quoted program is a
    /// syntax error in PowerShell, so the path has to be readable by both without quotes.
    /// `$BASH$PSHOME` becomes bash's own path in one and PowerShell's folder in the other.
    /// PowerShell would otherwise turn every failure into 1; in bash this is a plain `exit`.
    fn command(&self) -> io::Result<String> {
        let plain = |path: &Path| {
            let text = path.to_str()?.replace('\\', "/");
            text.chars()
                .all(|c| c.is_alphanumeric() || ":/._-~+".contains(c))
                .then_some(text)
        };
        let name = self.helper.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        plain(&self.helper)
            .or_else(|| plain(&short_path(self.helper.parent()?)?.join(name)))
            .map(|helper| format!("{helper} --managed $BASH$PSHOME; exit $LASTEXITCODE"))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "설치 폴더 이름에 공백이나 특수문자가 있어 연결할 수 없습니다",
                )
            })
    }

    /// Left by an uninstall that an installer started, so that installer can link again.
    fn relink_marker(&self) -> PathBuf {
        self.metadata.with_extension("relink")
    }
}

/// The 8.3 name, which has no spaces.
fn short_path(path: &Path) -> Option<PathBuf> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows::{Win32::Storage::FileSystem::GetShortPathNameW, core::PCWSTR};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut short = vec![0; 1024];
    // The input is null terminated and both buffers outlive the call.
    let len = unsafe { GetShortPathNameW(PCWSTR(wide.as_ptr()), Some(&mut short)) } as usize;
    (1..short.len())
        .contains(&len)
        .then(|| std::ffi::OsString::from_wide(&short[..len]).into())
}

#[derive(Serialize, Deserialize)]
struct Link {
    settings: PathBuf,
    original: Option<Value>,
    registered: Value,
}

impl Link {
    /// Only the command matters: other fields such as padding are the user's to edit.
    fn owns(&self, settings: &Value) -> bool {
        let command = self.registered["command"].as_str();
        command.is_some() && settings["statusLine"]["command"].as_str() == command
    }
}

fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn parse_settings(bytes: Option<&[u8]>) -> io::Result<Value> {
    let Some(bytes) = bytes else {
        return Ok(json!({}));
    };
    let data: Value =
        serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))?;
    if !data.is_object() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(data)
}

/// Damaged link data counts as none, otherwise nothing could be switched on or off again.
fn read_link(paths: &LinkPaths) -> io::Result<Option<Link>> {
    Ok(read_optional(&paths.metadata)?.and_then(|bytes| serde_json::from_slice(&bytes).ok()))
}

fn current_state(paths: &LinkPaths, settings: &Value, link: Option<&Link>) -> LinkState {
    if let Some(link) = link.filter(|link| link.owns(settings)) {
        let same = paths.command().is_ok_and(|command| {
            link.registered["command"]
                .as_str()
                .is_some_and(|old| old.eq_ignore_ascii_case(&command))
        });
        return if same {
            LinkState::Managed
        } else {
            LinkState::Conflict
        };
    }
    let status = &settings["statusLine"];
    let command = status["command"].as_str().unwrap_or_default();
    if status["type"] == "command" && legacy_command(paths, command).is_some() {
        LinkState::Legacy
    } else if mentions_helper(command) {
        LinkState::Conflict
    } else {
        LinkState::Off
    }
}

fn mentions_helper(text: &str) -> bool {
    text.to_ascii_lowercase().contains("widget-statusline")
}

fn legacy_command<'a>(paths: &LinkPaths, command: &'a str) -> Option<&'a str> {
    let command = command.trim_start();
    let (exe, rest) = if let Some(quoted) = command.strip_prefix('"') {
        quoted.split_once('"')?
    } else {
        command.split_at(command.find(char::is_whitespace).unwrap_or(command.len()))
    };
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let expected = paths.helper.to_str()?.replace('\\', "/");
    let old = exe.replace('\\', "/");
    if !old.eq_ignore_ascii_case(&expected) || rest.trim_start().starts_with("--managed") {
        return None;
    }
    Some(rest.trim_start())
}

pub fn adopt_existing(paths: &LinkPaths) -> io::Result<LinkState> {
    let state = inspect(paths)?;
    if state != LinkState::Conflict || !paths.helper.is_file() {
        return Ok(state);
    }
    // A saved registration identifies a managed install moved to another directory.
    let _lock = lock(paths)?;
    let Some(mut link) = read_link(paths)? else {
        return Ok(state);
    };
    let raw = read_optional(&paths.settings)?;
    let mut settings = parse_settings(raw.as_deref())?;
    if !link.owns(&settings) {
        return Ok(LinkState::Conflict);
    }
    let old = read_optional(&paths.metadata)?;
    if let Some(bytes) = raw.as_deref() {
        backup(&paths.settings, bytes)?;
    }
    link.registered["command"] = json!(paths.command()?);
    settings["statusLine"]["command"] = link.registered["command"].clone();
    let bytes = serde_json::to_vec(&link)?;
    replace_if_unchanged(&paths.metadata, old.as_deref(), &bytes)?;
    if let Err(error) = save_settings(&paths.settings, raw.as_deref(), &settings) {
        if read_optional(&paths.settings).ok().as_ref() == Some(&raw)
            && let Some(previous) = old
        {
            let _ = replace_if_unchanged(&paths.metadata, Some(&bytes), &previous);
        }
        return Err(error);
    }
    inspect(paths)
}

pub fn inspect(paths: &LinkPaths) -> io::Result<LinkState> {
    let settings = parse_settings(read_optional(&paths.settings)?.as_deref())?;
    Ok(current_state(paths, &settings, read_link(paths)?.as_ref()))
}

fn parent(path: &Path) -> io::Result<&Path> {
    path.parent()
        .ok_or_else(|| io::ErrorKind::InvalidInput.into())
}

fn replace_if_unchanged(path: &Path, previous: Option<&[u8]>, bytes: &[u8]) -> io::Result<()> {
    let dir = parent(path)?;
    fs::create_dir_all(dir)?;
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    if read_optional(path)?.as_deref() != previous {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "연결 중 설정이 변경되었습니다",
        ));
    }
    if previous.is_none() {
        staged.persist_noclobber(path)?;
    } else {
        staged.persist(path)?;
    }
    Ok(())
}

fn backup(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut copy = tempfile::Builder::new()
        .prefix("settings.json.bak-widget-")
        .tempfile_in(parent(path)?)?;
    copy.write_all(bytes)?;
    copy.as_file().sync_all()?;
    copy.keep()?;
    Ok(())
}

fn save_settings(path: &Path, previous: Option<&[u8]>, settings: &Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec_pretty(settings)?;
    bytes.push(b'\n');
    if previous.is_some_and(|b| b.starts_with(&[0xef, 0xbb, 0xbf])) {
        bytes.splice(..0, [0xef, 0xbb, 0xbf]);
    }
    replace_if_unchanged(path, previous, &bytes)?;
    if read_optional(path)?.as_deref() != Some(bytes.as_slice()) {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "저장된 설정이 변경되었습니다",
        ));
    }
    Ok(())
}

fn lock(paths: &LinkPaths) -> io::Result<File> {
    fs::create_dir_all(parent(&paths.metadata)?)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(paths.metadata.with_extension("lock"))?;
    file.try_lock().map_err(io::Error::from)?;
    Ok(file)
}

pub fn set_enabled(paths: &LinkPaths, enabled: bool) -> io::Result<LinkState> {
    let _lock = lock(paths)?;
    let raw = read_optional(&paths.settings)?;
    let mut settings = parse_settings(raw.as_deref())?;
    let link = read_link(paths)?;
    if !enabled {
        if let Some(link) = link.as_ref().filter(|link| link.owns(&settings)) {
            if let Some(bytes) = raw.as_deref() {
                backup(&paths.settings, bytes)?;
            }
            if let Some(original) = &link.original {
                settings["statusLine"]["command"] = original["command"].clone();
            } else {
                settings.as_object_mut().unwrap().remove("statusLine");
            }
            save_settings(&paths.settings, raw.as_deref(), &settings)?;
        }
        // A status line that wraps the helper by hand still needs the saved command.
        if !mentions_helper(
            settings["statusLine"]["command"]
                .as_str()
                .unwrap_or_default(),
        ) {
            let _ = fs::remove_file(&paths.metadata);
        }
    }
    let state = current_state(paths, &settings, link.as_ref().filter(|_| enabled));
    if state == LinkState::Legacy {
        if enabled {
            return Ok(state);
        }
        let command = settings["statusLine"]["command"]
            .as_str()
            .and_then(|cmd| legacy_command(paths, cmd))
            .ok_or(io::ErrorKind::InvalidData)?
            .to_owned();
        if let Some(bytes) = raw.as_deref() {
            backup(&paths.settings, bytes)?;
        }
        if command.is_empty() {
            settings.as_object_mut().unwrap().remove("statusLine");
        } else {
            settings["statusLine"]["command"] = json!(command);
        }
        save_settings(&paths.settings, raw.as_deref(), &settings)?;
        return inspect(paths);
    }
    if state == LinkState::Conflict || enabled == (state == LinkState::Managed) {
        return Ok(state);
    }
    if enabled {
        if !paths.helper.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "상태줄 보조 프로그램을 찾을 수 없습니다",
            ));
        }
        let original = settings.get("statusLine").cloned();
        if original.as_ref().is_some_and(|v| {
            v["type"] != "command" || v["command"].as_str().is_none_or(|s| s.trim().is_empty())
        }) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "기존 상태줄 형식을 확인할 수 없습니다",
            ));
        }
        let mut registered = original
            .clone()
            .unwrap_or_else(|| json!({"type":"command"}));
        registered["command"] = json!(paths.command()?);
        let link = Link {
            settings: paths.settings.clone(),
            original,
            registered: registered.clone(),
        };
        if let Some(bytes) = raw.as_deref() {
            backup(&paths.settings, bytes)?;
        }
        let old = read_optional(&paths.metadata)?;
        replace_if_unchanged(&paths.metadata, old.as_deref(), &serde_json::to_vec(&link)?)?;
        settings["statusLine"] = registered;
        if let Err(error) = save_settings(&paths.settings, raw.as_deref(), &settings) {
            // Keep the original command if the settings file might already refer to the helper.
            if read_optional(&paths.settings).ok().as_ref() == Some(&raw) {
                let _ = fs::remove_file(&paths.metadata);
            }
            return Err(error);
        }
    }
    inspect(paths)
}

/// `reinstalling` is an uninstall that an installer runs before copying its own files.
pub fn prepare_uninstall(paths: &LinkPaths, reinstalling: bool) -> io::Result<()> {
    let raw = read_optional(&paths.settings)?.unwrap_or_default();
    if !mentions_helper(&String::from_utf8_lossy(&raw)) {
        // Nothing here runs the helper, even if the file is damaged.
        let _ = fs::remove_file(&paths.metadata);
        return Ok(());
    }
    let linked = inspect(paths)? != LinkState::Off;
    if set_enabled(paths, false)? != LinkState::Off {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Claude 상태줄 연결을 확인해 주세요",
        ));
    }
    if reinstalling && linked {
        fs::write(paths.relink_marker(), b"")?;
    }
    Ok(())
}

/// Links again after an update that uninstalled the previous version first.
pub fn finish_install(paths: &LinkPaths) -> io::Result<()> {
    let marker = paths.relink_marker();
    let Ok(written) = fs::metadata(&marker).and_then(|m| m.modified()) else {
        return Ok(());
    };
    fs::remove_file(&marker)?;
    // An installer cancelled long ago must not switch the link on in a later install.
    if written.elapsed().is_ok_and(|age| age.as_secs() < 3600)
        && set_enabled(paths, true)? != LinkState::Managed
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

/// Runs for every status line update, so it needs nothing but the saved command.
pub fn previous_command(paths: &LinkPaths) -> io::Result<Option<String>> {
    let link = read_link(paths)?.ok_or(io::ErrorKind::NotFound)?;
    Ok(link
        .original
        .and_then(|item| item["command"].as_str().map(str::to_owned)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> (tempfile::TempDir, LinkPaths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = LinkPaths {
            settings: dir.path().join("설정 파일/settings.json"),
            helper: dir.path().join("Widget AI/widget-statusline.exe"),
            metadata: dir.path().join("local/link.json"),
        };
        fs::create_dir_all(paths.helper.parent().unwrap()).unwrap();
        fs::create_dir_all(paths.settings.parent().unwrap()).unwrap();
        fs::write(&paths.helper, b"test").unwrap();
        (dir, paths)
    }

    fn read(paths: &LinkPaths) -> Value {
        serde_json::from_slice(&fs::read(&paths.settings).unwrap()).unwrap()
    }

    #[test]
    fn uninstall_restores_only_link() {
        let (_dir, paths) = sample();
        let original = json!({"type":"command","command":"echo original","padding":2});
        fs::write(&paths.settings, json!({"statusLine":original}).to_string()).unwrap();
        set_enabled(&paths, true).unwrap();
        let mut edited = read(&paths);
        edited["theme"] = json!("dark");
        fs::write(&paths.settings, edited.to_string()).unwrap();
        prepare_uninstall(&paths, false).unwrap();
        assert_eq!(read(&paths), json!({"statusLine":original,"theme":"dark"}));
        prepare_uninstall(&paths, false).unwrap();
    }

    #[test]
    fn block_uninstall_on_restore_failure() {
        let (_dir, paths) = sample();
        set_enabled(&paths, true).unwrap();
        let linked = fs::read(&paths.settings).unwrap();
        let mut access = fs::metadata(&paths.settings).unwrap().permissions();
        access.set_readonly(true);
        fs::set_permissions(&paths.settings, access.clone()).unwrap();
        assert!(prepare_uninstall(&paths, false).is_err());
        assert_eq!(fs::read(&paths.settings).unwrap(), linked);
        #[allow(clippy::permissions_set_readonly_false)]
        access.set_readonly(false);
        fs::set_permissions(&paths.settings, access).unwrap();
        prepare_uninstall(&paths, false).unwrap();
        assert!(read(&paths).get("statusLine").is_none());
    }

    #[test]
    fn edited_fields_do_not_block() {
        let (_dir, paths) = sample();
        let original = json!({"statusLine":{"type":"command","command":"echo a"}});
        fs::write(&paths.settings, original.to_string()).unwrap();
        set_enabled(&paths, true).unwrap();
        let mut edited = read(&paths);
        edited["statusLine"]["padding"] = json!(3);
        fs::write(&paths.settings, edited.to_string()).unwrap();
        assert_eq!(inspect(&paths).unwrap(), LinkState::Managed);
        prepare_uninstall(&paths, false).unwrap();
        assert_eq!(
            read(&paths)["statusLine"],
            json!({"type":"command","command":"echo a","padding":3})
        );
    }

    #[test]
    fn unrelated_settings_do_not_block() {
        let (_dir, paths) = sample();
        fs::write(&paths.settings, b"{bad").unwrap();
        prepare_uninstall(&paths, false).unwrap();
        fs::write(&paths.settings, b"{bad widget-statusline.exe").unwrap();
        assert!(prepare_uninstall(&paths, false).is_err());
        assert!(paths.helper.exists());
    }

    #[test]
    fn keep_key_order() {
        let (_dir, paths) = sample();
        let text = r#"{"theme":"dark","statusLine":{"type":"command","command":"a"},"env":{"Z":"1","A":"2"}}"#;
        fs::write(&paths.settings, text).unwrap();
        set_enabled(&paths, true).unwrap();
        set_enabled(&paths, false).unwrap();
        let compact: String = fs::read_to_string(&paths.settings)
            .unwrap()
            .split_whitespace()
            .collect();
        assert_eq!(compact, text);
    }

    #[test]
    fn previous_command_from_any_folder() {
        let (_dir, mut paths) = sample();
        let original = json!({"statusLine":{"type":"command","command":"echo a"}});
        fs::write(&paths.settings, original.to_string()).unwrap();
        set_enabled(&paths, true).unwrap();
        paths.settings = paths.settings.with_file_name("other.json");
        paths.helper = PathBuf::from("d:/other/widget-statusline.exe");
        assert_eq!(previous_command(&paths).unwrap().unwrap(), "echo a");
    }

    #[test]
    fn adopt_existing_once() {
        let (_dir, paths) = sample();
        let original = format!(
            r#""{}" pwsh.exe -NoProfile -File "C:/Scripts/statusline.ps1""#,
            paths.helper.display()
        );
        let settings = json!({"statusLine":{"type":"command","command":original}});
        fs::write(&paths.settings, settings.to_string()).unwrap();
        let before = fs::read(&paths.settings).unwrap();
        assert_eq!(adopt_existing(&paths).unwrap(), LinkState::Legacy);
        assert_eq!(adopt_existing(&paths).unwrap(), LinkState::Legacy);
        assert_eq!(set_enabled(&paths, true).unwrap(), LinkState::Legacy);
        assert_eq!(fs::read(&paths.settings).unwrap(), before);
    }

    #[test]
    fn legacy_unlink() {
        let (_dir, paths) = sample();
        let old = r#"pwsh.exe -NoProfile -File "C:/Scripts/test.ps1""#;
        let prefix = paths.helper.to_string_lossy().replace('\\', "/");
        let cmd = format!(r#""{prefix}" {old}"#);
        fs::write(
            &paths.settings,
            json!({"statusLine":{"type":"command","command":cmd},"keep":true}).to_string(),
        )
        .unwrap();
        assert_eq!(set_enabled(&paths, false).unwrap(), LinkState::Off);
        assert_eq!(read(&paths)["statusLine"]["command"], old);
        assert_eq!(read(&paths)["keep"], true);
        let custom =
            json!({"statusLine":{"type":"command","command":"echo widget-statusline.exe"}});
        fs::write(&paths.settings, custom.to_string()).unwrap();
        assert_eq!(set_enabled(&paths, false).unwrap(), LinkState::Conflict);
        assert_eq!(read(&paths), custom);
    }

    #[test]
    fn managed_path_migration() {
        let (_dir, mut paths) = sample();
        set_enabled(&paths, true).unwrap();
        paths.helper = paths
            .helper
            .with_file_name("widget-statusline.exe")
            .parent()
            .unwrap()
            .join("moved/widget-statusline.exe");
        fs::create_dir_all(paths.helper.parent().unwrap()).unwrap();
        fs::write(&paths.helper, b"new").unwrap();
        assert_eq!(adopt_existing(&paths).unwrap(), LinkState::Managed);
        assert_eq!(
            read(&paths)["statusLine"]["command"],
            paths.command().unwrap()
        );
        assert_eq!(set_enabled(&paths, false).unwrap(), LinkState::Off);
    }

    #[test]
    fn reinstall_links_again() {
        let (_dir, paths) = sample();
        let original = json!({"statusLine":{"type":"command","command":"echo a"}});
        fs::write(&paths.settings, original.to_string()).unwrap();
        // Never linked: nothing to bring back.
        prepare_uninstall(&paths, true).unwrap();
        finish_install(&paths).unwrap();
        assert_eq!(read(&paths), original);

        set_enabled(&paths, true).unwrap();
        prepare_uninstall(&paths, true).unwrap();
        assert_eq!(read(&paths), original);
        finish_install(&paths).unwrap();
        assert_eq!(inspect(&paths).unwrap(), LinkState::Managed);

        prepare_uninstall(&paths, false).unwrap();
        finish_install(&paths).unwrap();
        assert_eq!(read(&paths), original);

        fs::write(paths.relink_marker(), b"").unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        let marker = OpenOptions::new().write(true).open(paths.relink_marker());
        marker.unwrap().set_modified(old).unwrap();
        finish_install(&paths).unwrap();
        assert_eq!(read(&paths), original);
        assert!(!paths.relink_marker().exists());
    }

    #[test]
    fn wrapped_helper_keeps_working() {
        let (_dir, paths) = sample();
        let original = json!({"statusLine":{"type":"command","command":"echo a"}});
        fs::write(&paths.settings, original.to_string()).unwrap();
        set_enabled(&paths, true).unwrap();
        let mut edited = read(&paths);
        let command = edited["statusLine"]["command"].as_str().unwrap();
        edited["statusLine"]["command"] = json!(format!("time {command}"));
        fs::write(&paths.settings, edited.to_string()).unwrap();
        assert!(prepare_uninstall(&paths, false).is_err());
        assert_eq!(read(&paths), edited);
        assert_eq!(previous_command(&paths).unwrap().unwrap(), "echo a");
    }

    #[test]
    fn unlinked_reinstall_stays_off() {
        let (_dir, paths) = sample();
        let settings = json!({"permissions":{"allow":["Bash(widget-statusline.exe)"]}});
        fs::write(&paths.settings, settings.to_string()).unwrap();
        prepare_uninstall(&paths, true).unwrap();
        finish_install(&paths).unwrap();
        assert_eq!(read(&paths), settings);
    }

    #[test]
    fn follow_linked_folder() {
        let (_dir, mut paths) = sample();
        set_enabled(&paths, true).unwrap();
        let linked = paths.settings.clone();
        paths.settings = linked.with_file_name("other.json");
        let paths = paths.follow_link();
        assert_eq!(paths.settings, linked);
        fs::write(&linked, b"{}").unwrap();
        let paths = LinkPaths {
            settings: linked.with_file_name("other.json"),
            ..paths
        }
        .follow_link();
        assert_ne!(paths.settings, linked);
    }

    #[test]
    fn round_trip_empty() {
        let (_dir, paths) = sample();
        assert_eq!(inspect(&paths).unwrap(), LinkState::Off);
        assert!(!paths.settings.exists());
        assert_eq!(set_enabled(&paths, true).unwrap(), LinkState::Managed);
        assert_eq!(previous_command(&paths).unwrap(), None);
        assert_eq!(set_enabled(&paths, false).unwrap(), LinkState::Off);
        assert!(read(&paths).get("statusLine").is_none());
        let original =
            json!({"type":"command","command":"pwsh -File \"D:/테스트 폴더/a.ps1\"","padding":3});
        fs::write(&paths.settings, json!({"statusLine":original}).to_string()).unwrap();
        set_enabled(&paths, true).unwrap();
        assert_eq!(
            previous_command(&paths).unwrap().unwrap(),
            original["command"]
        );
        assert_eq!(read(&paths)["statusLine"]["padding"], 3);
        set_enabled(&paths, false).unwrap();
        assert_eq!(read(&paths)["statusLine"], original);
    }

    #[test]
    fn preserve_other_edits() {
        let (_dir, paths) = sample();
        fs::write(&paths.settings, r#"{"theme":"dark"}"#).unwrap();
        set_enabled(&paths, true).unwrap();
        let mut current = read(&paths);
        current["theme"] = json!("light");
        fs::write(&paths.settings, current.to_string()).unwrap();
        set_enabled(&paths, false).unwrap();
        assert_eq!(read(&paths), json!({"theme":"light"}));
    }

    #[test]
    fn manual_override() {
        let (_dir, paths) = sample();
        set_enabled(&paths, true).unwrap();
        let manual = json!({"statusLine":{"type":"command","command":"custom"}});
        fs::write(&paths.settings, manual.to_string()).unwrap();
        assert_eq!(inspect(&paths).unwrap(), LinkState::Off);
        // The new command can be linked, and restoring brings back that one.
        assert_eq!(set_enabled(&paths, true).unwrap(), LinkState::Managed);
        assert_eq!(previous_command(&paths).unwrap().unwrap(), "custom");
        assert_eq!(set_enabled(&paths, false).unwrap(), LinkState::Off);
        assert_eq!(read(&paths), manual);
        set_enabled(&paths, true).unwrap();
        fs::write(&paths.settings, manual.to_string()).unwrap();
        prepare_uninstall(&paths, false).unwrap();
        assert_eq!(read(&paths), manual);
        assert!(!paths.metadata.exists());
    }

    #[test]
    fn reject_corrupt_or_changed() {
        let (dir, mut paths) = sample();
        fs::write(&paths.settings, b"{bad").unwrap();
        assert!(set_enabled(&paths, true).is_err());
        assert_eq!(fs::read(&paths.settings).unwrap(), b"{bad");
        fs::write(&paths.settings, b"{}").unwrap();
        fs::write(&paths.settings, br#"{"other":true}"#).unwrap();
        assert!(replace_if_unchanged(&paths.settings, Some(b"{}"), b"{}").is_err());
        assert_eq!(read(&paths)["other"], true);
        paths.metadata = dir.path().join("blocked/link.json");
        fs::write(paths.metadata.parent().unwrap(), b"blocked").unwrap();
        assert!(set_enabled(&paths, true).is_err());
        assert_eq!(read(&paths)["other"], true);
    }

    #[test]
    fn repeat_toggle() {
        let (_dir, paths) = sample();
        fs::write(&paths.settings, br#"{"theme":"dark"}"#).unwrap();
        set_enabled(&paths, true).unwrap();
        let data = fs::read(&paths.settings).unwrap();
        let count = fs::read_dir(paths.settings.parent().unwrap())
            .unwrap()
            .count();
        set_enabled(&paths, true).unwrap();
        assert_eq!(fs::read(&paths.settings).unwrap(), data);
        assert_eq!(
            fs::read_dir(paths.settings.parent().unwrap())
                .unwrap()
                .count(),
            count
        );
        set_enabled(&paths, false).unwrap();
        assert_eq!(set_enabled(&paths, false).unwrap(), LinkState::Off);
    }
}
