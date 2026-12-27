//! Multi-document tab strip using Lipos 0.5.0 variants, icons, and unified unsaved-changes guard.

use lipos::prelude::*;
use lipos::widgets::{Button, ButtonVariant, Decoration, FlexBox, LineIcon, Space, Tooltip};

use crate::state::{TabSummary, UiState};
use crate::templates::DocTemplate;

pub fn view(state: &UiState) -> impl IntoNode {
    let s_item = state.clone();
    let s_add = state.clone();
    let s_tpl = state.clone();
    let s_imp = state.clone();

    let strip = FlexBox::row()
        .width(Length::Shrink)
        .hug()
        .gap(5.0)
        .align_items(AlignItems::Center)
        .repeat(&state.tabs_model, move |tab: Signal<TabSummary>, _| {
            let st_switch = s_item.clone();
            let st_close = s_item.clone();
            let t_switch = tab.clone();
            let t_close = tab.clone();

            let label = tab.map(|t| {
                let dirty_mark = if t.dirty { " •" } else { "" };
                let mut title = t.title.clone();
                if title.chars().count() > 24 {
                    let short: String = title.chars().take(22).collect();
                    title = format!("{short}…");
                }
                format!("{title}{dirty_mark}")
            });

            let bg = tab
                .zip(&st_switch.appearance)
                .zip(&st_switch.system_palette)
                .map(|((t, preset), sys)| {
                    if t.active {
                        Paint::Solid(preset.selection_tint(*sys))
                    } else {
                        Paint::Solid(Color::TRANSPARENT)
                    }
                });
            let border = tab
                .zip(&st_switch.appearance)
                .zip(&st_switch.system_palette)
                .map(|((t, preset), sys)| {
                    if t.active {
                        preset.accent_color(*sys)
                    } else {
                        preset.subtle_border(*sys)
                    }
                });

            Decoration::new(
                lipos::row![
                    Button::new(label)
                        .variant(ButtonVariant::Ghost)
                        .font_size(12.5)
                        .on_clicked(move || st_switch.switch_tab(t_switch.get().id)),
                    Button::new("×")
                        .variant(ButtonVariant::Ghost)
                        .font_size(12.5)
                        .on_clicked(move || st_close.request_close_tab(t_close.get().id)),
                ]
                .gap(1.0)
                .align_items(AlignItems::Center),
            )
            .background(bg)
            .border_color(border)
            .border_width(1.0)
            .border_radius(6.0)
            .padding(2.0)
        });

    FlexBox::row()
        .width(Length::Fill)
        .hug()
        .padding(6.0)
        .gap(6.0)
        .wrap(FlexWrap::Wrap)
        .align_items(AlignItems::Center)
        .child(strip)
        .child(Tooltip::new(
            Button::new("+ Mới")
                .variant(ButtonVariant::Outline)
                .font_size(12.5)
                .on_clicked(move || s_add.new_tab_from_template(DocTemplate::Blank)),
            "Tạo tài liệu .demen mới (Ctrl+N)",
        ))
        .item(FlexItem::grow(Space::new(0.0, 0.0), 1.0))
        .child(
            Button::new("Mẫu & Gần đây")
                .icon(LineIcon::Folder)
                .variant(ButtonVariant::Ghost)
                .font_size(12.5)
                .on_clicked(move || s_tpl.show_recent_drawer.update(|v| *v = !*v)),
        )
        .child(
            Button::new("Nhập Office…")
                .variant(ButtonVariant::Ghost)
                .font_size(12.5)
                .on_clicked(move || s_imp.pick_import_file()),
        )
}
