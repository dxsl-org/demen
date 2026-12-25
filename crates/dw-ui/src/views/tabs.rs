//! Multi-document tab strip for switching, creating, and safely closing `.demen` tabs.

use lipos::prelude::*;
use lipos::widgets::{Button, Dialog, FlexBox};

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
        .gap(4.0)
        .align_items(AlignItems::Center)
        .repeat(&state.tabs_model, move |tab: Signal<TabSummary>, _| {
            let st_switch = s_item.clone();
            let st_close = s_item.clone();
            let t_switch = tab.clone();
            let t_close = tab.clone();

            let label = tab.map(|t| {
                let active_mark = if t.active { "● " } else { "" };
                let dirty_mark = if t.dirty { " *" } else { "" };
                let mut title = t.title.clone();
                if title.chars().count() > 24 {
                    let short: String = title.chars().take(22).collect();
                    title = format!("{short}…");
                }
                format!("{active_mark}{title}{dirty_mark}")
            });

            lipos::row![
                Button::new(label)
                    .font_size(12.5)
                    .on_clicked(move || st_switch.switch_tab(t_switch.get().id)),
                Button::new("×")
                    .font_size(12.5)
                    .on_clicked_cx(move |cx, _| {
                        let cur = t_close.get().clone();
                        let st = st_close.clone();
                        if cur.dirty {
                            let id = cur.id;
                            let name = cur.title.clone();
                            cx.push_modal(
                                Dialog::new(format!("Đóng \"{name}\"?"))
                                    .message("Tài liệu có thay đổi chưa lưu. Bạn vẫn muốn đóng thẻ này?")
                                    .button("Huỷ", || {})
                                    .primary_button("Đóng thẻ", move || st.close_tab(id)),
                            );
                        } else {
                            st.close_tab(cur.id);
                        }
                    }),
            ]
            .gap(1.0)
            .align_items(AlignItems::Center)
        });

    lipos::row![
        strip,
        Button::new("+ Mới")
            .font_size(12.5)
            .on_clicked(move || s_add.new_tab_from_template(DocTemplate::Blank)),
        Button::new("Mẫu & Gần đây")
            .font_size(12.5)
            .on_clicked(move || s_tpl.show_recent_drawer.update(|v| *v = !*v)),
        Button::new("Nhập Office…")
            .font_size(12.5)
            .on_clicked(move || s_imp.pick_import_file()),
    ]
    .padding(6.0)
    .gap(6.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center)
}
