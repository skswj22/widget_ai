pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("위젯 창을 열 수 없습니다")
}
pub mod model;
pub mod providers;
pub mod statusline;
pub mod tokens;
