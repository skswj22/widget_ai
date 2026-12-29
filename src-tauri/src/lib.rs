pub fn run() {
    tauri::Builder::default()
        .manage(refresh::Shared::default())
        .manage(windows::Mini::default())
        .manage(modes::Shared::default())
        .invoke_handler(tauri::generate_handler![
            refresh::snapshot,
            modes::close_popup,
            modes::show_menu
        ])
        .on_menu_event(|app, event| modes::on_menu(app, event.id().as_ref()))
        .on_window_event(modes::on_window_event)
        .setup(|app| {
            modes::start(app.handle())?;
            windows::start(app.handle().clone());
            refresh::start(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("위젯 창을 열 수 없습니다")
}
pub mod claude_link;
pub mod model;
pub mod modes;
pub mod providers;
pub mod refresh;
pub mod statusline;
pub mod tokens;
pub mod windows;
