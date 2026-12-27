//! Demen — pure offline native desktop Office Suite for `.demen` living documents.
#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use dw_ui::runtime::{DialogBridge, UiMsg};
use dw_ui::state::UiState;
use dw_ui::views;
use lipos::App;
use lipos::theme::system_palette;
use tracing_subscriber::EnvFilter;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let bridge = DialogBridge::new();

    lipos_winit::Window::new("Demen — Tài liệu sống .demen", (1360, 860))
        .min_size((960, 600))
        .centered(true)
        .run_app(move |renderer| {
            let ui_state = UiState::new(Some(bridge.clone()));
            let sys = system_palette();
            ui_state.system_palette.set(sys);
            ui_state.load_recent();
            ui_state.load_preferences();

            let ui_theme = ui_state.clone();
            let theme_sub = ui_state.appearance.subscribe(move || {
                ui_theme.refresh_render_only();
            });
            ui_state.appearance.keep(theme_sub);

            let mut app = App::with_fonts(
                views::root_view(&ui_state),
                renderer,
                lipos_winit::system_fonts(),
            );
            app.set_font_size(14.5);
            ui_state.attach_close_handle(app.close_handle());

            let design_sig = ui_state.appearance.map(|preset| preset.design());
            let palette_sig = ui_state.appearance.map(move |preset| preset.palette(sys));
            app.follow_design(design_sig);
            app.follow_palette(palette_sig);

            let tx = app.channel({
                let ui = ui_state.clone();
                move |msg: UiMsg| ui.apply(msg)
            });
            bridge.attach_sender(tx);

            for arg_path in std::env::args().skip(1) {
                ui_state.open_file_in_tab(arg_path);
            }

            app
        })?;

    Ok(())
}
