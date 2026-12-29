pub fn run() {
    tauri::Builder::default()
        .manage(refresh::Shared::default())
        .manage(windows::Mini::default())
        .invoke_handler(tauri::generate_handler![refresh::snapshot])
        .setup(|app| {
            use tauri::Manager;
            app.state::<windows::Mini>().set_visible(true);
            windows::start(app.handle().clone());
            refresh::start(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("위젯 창을 열 수 없습니다")
}
pub mod model;
pub mod providers;
pub mod refresh;
pub mod statusline;
pub mod tokens;
pub mod windows;
