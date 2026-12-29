#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The installer and uninstaller call these instead of opening the widget.
    use widget_ai_lib::claude::link::{LinkPaths, finish_install, prepare_uninstall};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let done = match args.first().and_then(|arg| arg.to_str()) {
        Some("--prepare-uninstall") => {
            let reinstalling = args.get(1).is_some_and(|arg| arg == "--reinstalling");
            LinkPaths::current().and_then(|paths| prepare_uninstall(&paths, reinstalling))
        }
        Some("--finish-install") => LinkPaths::current().and_then(|paths| finish_install(&paths)),
        _ => return widget_ai_lib::run(),
    };
    std::process::exit(done.is_err().into())
}
