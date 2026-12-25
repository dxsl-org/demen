//! Demen — pure offline native desktop Office Suite for `.demen` living documents.
#![forbid(unsafe_code)]

use dw_ui::runtime::{DialogBridge, UiMsg};
use dw_ui::state::UiState;
use dw_ui::theme::{DEMEN_DESIGN, ThemeMode};
use dw_ui::views;
use lipos::App;
use lipos::theme::{SystemPalette, system_palette};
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
            ui_state.system_palette.set(system_palette());
            ui_state.load_recent();

            let ui_theme = ui_state.clone();
            let theme_sub = ui_state.theme_mode.subscribe(move || {
                ui_theme.refresh_render_only();
            });
            ui_state.theme_mode.keep(theme_sub);

            let mut app = App::with_fonts(
                views::root_view(&ui_state),
                renderer,
                lipos_winit::system_fonts(),
            );
            app.set_font_size(14.0);
            app.set_design(&DEMEN_DESIGN);

            let palette_sig = ui_state.theme_mode.map(|mode| match mode {
                ThemeMode::System => system_palette(),
                ThemeMode::Light => SystemPalette::Light,
                ThemeMode::Dark => SystemPalette::Dark,
            });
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
