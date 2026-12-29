#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--prepare-uninstall")) {
        use widget_ai_lib::claude_link::{LinkPaths, prepare_uninstall};
        if LinkPaths::current()
            .and_then(|paths| prepare_uninstall(&paths))
            .is_err()
        {
            std::process::exit(1);
        }
        return;
    }

    widget_ai_lib::run()
}
