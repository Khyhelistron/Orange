#![recursion_limit = "256"] // the settings are one long json!
pub mod app;
pub mod backup;
pub mod battles;
pub mod bot;
pub mod course;
pub mod discord;
mod discord_login;
pub mod emulator;
pub mod events;
mod guard;
pub mod hotkeys;
mod installer;
pub mod login;
pub mod look;
pub mod matches;
pub mod models;
pub mod remote;
mod report;
mod safe;
pub mod setup;
pub mod skins;
pub mod store;
pub mod sync;
mod tag;
pub mod telegram;
pub mod trophies;
pub mod update;
pub mod video;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    WindowEvent,
};

pub fn run() {
    if let Some(code) = models::admin_cli() {
        std::process::exit(code);
    }
    if setup::install_mode() || !update::begin() {
        return;
    }
    let mut app = tauri::Builder::default();
    // one window is enough, except for tests that run side by side
    if !(cfg!(debug_assertions) && std::env::var_os("ORANGE_MANY").is_some()) {
        app = app.plugin(tauri_plugin_single_instance::init(|h, _, _| app::show(h)));
    }
    app
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--minimized"])))
        .setup(|a| {
            let h = a.handle();
            let _ = emulator::ASK.set(setup::ask);
            app::App::boot(h);
            // browser data stays with the app's other files; sounds must also play when the schedule starts the bot
            let dev = h.config().build.dev_url.clone().filter(|_| tauri::is_dev());
            let w = tauri::WebviewWindowBuilder::from_config(h, &h.config().app.windows[0])?
                .data_directory(store::data_dir().join("webview"))
                // Graphite smooths slanted lines with four samples only, the older way computes every edge exactly
                .additional_browser_args(&format!("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,SkiaGraphite --gpu-rasterization-msaa-sample-count=0 --autoplay-policy=no-user-gesture-required {}", std::env::var("ORANGE_BROWSER_ARGS").ok().filter(|_| cfg!(debug_assertions)).unwrap_or_default()))
                // a file dropped on the window must not take the place of the page
                .on_navigation(move |u| guard::own_page(u, dev.as_ref()))
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                .build()?;
            app::app().set_window(&w);
            let item = |id: &str| MenuItem::with_id(h, id, id, true, None::<&str>);
            let items = [item("open")?, item("toggle")?, item("quit")?];
            let menu = Menu::with_items(h, &[&items[0], &items[1], &items[2]])?;
            TrayIconBuilder::with_id("tray").tooltip("Orange").icon(a.default_window_icon().cloned().ok_or("icon")?).menu(&menu).show_menu_on_left_click(false)
                .on_menu_event(|h, e| match e.id().as_ref() {
                    "open" => app::show(h),
                    "toggle" => app::app().toggle_all(),
                    _ => h.exit(0),
                })
                .on_tray_icon_event(|t, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        app::show(t.app_handle());
                    }
                })
                .build(h)?;
            app::app().set_tray(items);
            // the page shows the window itself once it is drawn; started with Windows it stays in the tray
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() != "main" {
                return;
            }
            match e {
                WindowEvent::CloseRequested { api, .. } if app::app().set.b("close_to_tray") => {
                    api.prevent_close();
                    let _ = w.hide();
                    app::app().drawn(false);
                }
                WindowEvent::Focused(true) => {
                    app::app().drawn(true);
                    app::app().back();
                }
                WindowEvent::Resized(_) => app::app().resized(),
                WindowEvent::Moved(p) => app::moved(p),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            app::get_state, app::setup_do, app::setup_look, app::setup_tap, app::set_settings, app::bot_start, app::bot_stop, app::bot_pause, app::stats, app::match_detail, app::frame, app::devices,
            app::account_add, app::account_set, app::account_remove, app::check_player, app::fetch_tag, app::link_code, app::link_forget, app::qr, app::key_mail, app::key_link, app::key_other, app::web, app::set_autostart, app::open, app::mini, app::ready,
            app::deck_fix, app::stop_after, app::stay_on, app::plan_check, app::away, app::away_seen, app::undo, app::backup_save, app::backup_look, app::backup_use, app::match_video, login::login_look, login::login_enter, login::login_discord, login::login_discord_stop, login::account_do, login::account_discord, login::login_out,
            skins::skins, skins::skin_file, skins::skin_put, skins::skin_del, skins::skin_open, skins::save_file, skins::share_put, skins::share_get, skins::share_list, skins::share_remove, sync::sync_set, report::report_look, report::report_send, update::update_go
        ])
        .build(tauri::generate_context!())
        .expect("Orange")
        .run(|_, e| {
            if let tauri::RunEvent::Exit = e {
                app::app().close();
            }
        });
}
