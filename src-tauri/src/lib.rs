pub fn run() {
    tauri::Builder::default()
        .manage(usage::refresh::Shared::default())
        .manage(ui::Mini::default())
        .manage(ui::modes::Shared::load())
        .invoke_handler(tauri::generate_handler![
            usage::refresh::snapshot,
            ui::modes::close_popup,
            ui::modes::show_menu,
            ui::modes::open_repo,
            ui::setup::picker,
            ui::setup::choose_tools
        ])
        .on_menu_event(|app, event| ui::modes::on_menu(app, event.id().as_ref()))
        .on_window_event(ui::modes::on_window_event)
        .setup(|app| {
            ui::modes::start(app.handle())?;
            ui::start(app.handle().clone());
            usage::refresh::start(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("위젯 창을 열 수 없습니다")
}
pub mod claude;
pub mod ui;
pub mod usage;
