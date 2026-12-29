pub fn run() {
    tauri::Builder::default()
        .manage(refresh::Shared::default())
        .invoke_handler(tauri::generate_handler![refresh::snapshot])
        .setup(|app| {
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
