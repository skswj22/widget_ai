pub fn run() {
    let Some(instance) = ui::instance::claim("Local\\com.skswj22.widgetai") else {
        return;
    };
    tauri::Builder::default()
        .manage(usage::refresh::Shared::default())
        .manage(ui::Mini::default())
        .manage(update::Found::default())
        .manage(ui::modes::Shared::load())
        .invoke_handler(tauri::generate_handler![
            usage::refresh::snapshot,
            usage::refresh::refresh,
            ui::modes::close_popup,
            ui::modes::menu,
            ui::modes::open_repo,
            ui::modes::set_theme,
            ui::modes::set_fast,
            ui::autostart::set_autostart,
            ui::setup::picker,
            ui::setup::choose_tools,
            update::check_update,
            update::install_update
        ])
        .on_menu_event(|app, event| ui::modes::on_menu(app, event.id().as_ref()))
        .on_window_event(ui::modes::on_window_event)
        .setup(move |app| {
            let handle = app.handle().clone();
            ui::modes::start(app.handle())?;
            ui::start(app.handle().clone());
            usage::refresh::start(app.handle());
            update::start(app.handle());
            instance.on_repeat(move || {
                let app = handle.clone();
                let _ = handle.run_on_main_thread(move || ui::modes::show(&app));
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("위젯 창을 열 수 없습니다")
}
pub mod claude;
pub mod ui;
pub mod update;
pub mod usage;
