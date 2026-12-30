//! Starts the widget when the user signs in, through the `Run` key.
use std::{io, path::PathBuf};
use windows::{
    Win32::{Foundation::*, System::Registry::*},
    core::{HSTRING, PCWSTR, w},
};

/// Tauri's uninstaller deletes the `Run` value with this name.
const NAME: PCWSTR = w!("widget_ai");

struct Entry {
    run: HSTRING,
    /// Task Manager and the Windows settings switch an entry off here and leave `run` alone.
    approved: HSTRING,
    exe: PathBuf,
}

impl Entry {
    fn current() -> io::Result<Self> {
        Ok(Self {
            run: HSTRING::from("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            approved: HSTRING::from(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
            ),
            exe: std::env::current_exe()?,
        })
    }

    /// Whether Windows will really start this very file.
    fn enabled(&self) -> bool {
        let exe = self.exe.to_string_lossy().to_lowercase();
        let ours = |command: String| command.trim_matches('"').to_lowercase() == exe;
        read_text(&self.run).is_some_and(ours) && !switched_off(&self.approved)
    }

    fn set(&self, on: bool) -> windows::core::Result<()> {
        if !on {
            return delete(&self.run);
        }
        delete(&self.approved)?;
        write_text(&self.run, &format!("\"{}\"", self.exe.display()))
    }
}

pub(super) fn enabled() -> bool {
    Entry::current().is_ok_and(|entry| entry.enabled())
}

/// Answers with what Windows will really do, so a change that failed does not look done.
#[tauri::command]
pub fn set_autostart(enabled: bool) -> bool {
    let _ = Entry::current().map(|entry| entry.set(enabled));
    self::enabled()
}

/// An odd first byte means off. Windows does not document this.
fn switched_off(key: &HSTRING) -> bool {
    let mut data = [0u8; 12];
    let mut size = data.len() as u32;
    let kind = RRF_RT_REG_BINARY;
    let into = Some(data.as_mut_ptr().cast());
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            NAME,
            kind,
            None,
            into,
            Some(&mut size),
        )
    };
    read.is_ok() && data[0] % 2 == 1
}

fn delete(key: &HSTRING) -> windows::core::Result<()> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) } {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
        result => result.ok(),
    }
}

fn read_text(key: &HSTRING) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    let data = Some(text.as_mut_ptr().cast());
    let kind = RRF_RT_REG_SZ;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            NAME,
            kind,
            None,
            data,
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    // The size counts the closing zero.
    Some(String::from_utf16_lossy(
        &text[..(size as usize / 2).saturating_sub(1)],
    ))
}

fn write_text(key: &HSTRING, text: &str) -> windows::core::Result<()> {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let data = Some(text.as_ptr().cast());
    let size = size_of_val(&text[..]) as u32;
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, NAME, REG_SZ.0, data, size) }.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Holds made-up keys, so the real startup entries are left alone.
    struct Root(HSTRING);
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &self.0) };
        }
    }

    fn write(key: &HSTRING, command: &str) {
        write_text(key, command).unwrap();
    }

    /// What Task Manager leaves: a state and the time it was switched off.
    fn mark(key: &HSTRING, state: u8) {
        let mut data = [0u8; 12];
        data[0] = state;
        let data_ptr = Some(data.as_ptr().cast());
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, NAME, REG_BINARY.0, data_ptr, 12) }
            .ok()
            .unwrap();
    }

    #[test]
    fn follows_windows() {
        let root = format!("Software\\widget_ai-test-{}", std::process::id());
        let _root = Root(HSTRING::from(&root));
        let entry = Entry {
            run: HSTRING::from(format!("{root}\\Run")),
            approved: HSTRING::from(format!("{root}\\Approved")),
            exe: PathBuf::from(r"C:\한글 폴더\Widget AI\widget_ai.exe"),
        };
        assert!(!entry.enabled());
        entry.set(false).unwrap();

        entry.set(true).unwrap();
        let command = r#""C:\한글 폴더\Widget AI\widget_ai.exe""#;
        assert_eq!(read_text(&entry.run).as_deref(), Some(command));
        assert!(entry.enabled());
        write(&entry.run, r"c:\한글 폴더\widget ai\WIDGET_AI.EXE");
        assert!(entry.enabled());

        for (state, on) in [(2, true), (3, false), (6, true), (7, false)] {
            mark(&entry.approved, state);
            assert_eq!(entry.enabled(), on, "{state}");
        }
        entry.set(true).unwrap();
        assert!(entry.enabled());

        write(&entry.run, r#""C:\Other\widget_ai.exe""#);
        assert!(!entry.enabled());
        entry.set(true).unwrap();
        assert!(entry.enabled());
        entry.set(false).unwrap();
        assert!(!entry.enabled());
        assert_eq!(read_text(&entry.run), None);
    }
}
