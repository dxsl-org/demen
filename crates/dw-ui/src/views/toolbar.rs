//! Streamlined Office toolbar: primary actions (outline, view modes, undo/redo, save, search,
//! direct OS clipboard image+text paste, appearance preset) + compact quick-insert strip with `+ Ảnh`.

use lipos::prelude::*;
use lipos::widgets::{Button, Divider, FlexBox, Text};

use crate::state::{DocViewMode, UiState};
use crate::templates::InsertBlockKind;

pub fn view(state: &UiState) -> impl IntoNode {
    let s_outline = state.clone();
    let s_undo = state.clone();
    let s_redo = state.clone();
    let s_save = state.clone();
    let s_find = state.clone();
    let s_paste = state.clone();
    let s_export = state.clone();
    let s_fmt = state.clone();
    let s_design = state.clone();
    let s_img = state.clone();

    let mut mode_row = lipos::row![].gap(3.0).align_items(AlignItems::Center);
    for mode in DocViewMode::ALL {
        let st = state.clone();
        let label = state.doc_view_mode.map(move |cur| {
            if *cur == mode {
                format!("● {}", mode.label())
            } else {
                mode.label().to_owned()
            }
        });
        mode_row = mode_row.child(Button::new(label).on_clicked(move || {
            st.doc_view_mode.set(mode);
        }));
    }

    let primary_row = lipos::row![
        Button::new(state.show_outline.map(|on| {
            if *on { "☰" } else { "☰ Mục lục" }.to_owned()
        }))
        .on_clicked(move || s_outline.show_outline.update(|v| *v = !*v)),
        mode_row,
        Button::new("↶").on_clicked(move || s_undo.undo()),
        Button::new("↷").on_clicked(move || s_redo.redo()),
        Button::new("Lưu").on_clicked(move || s_save.save_current()),
        Button::new("🔍 Tìm").on_clicked(move || {
            if *s_find.show_search_bar.get() {
                s_find.show_search_bar.set(false);
            } else {
                s_find.open_search_bar();
            }
        }),
        Button::new("📋 Dán").on_clicked_cx(move |cx, _| {
            if let Some(bmp) = cx.platform().clipboard_image() {
                s_paste.paste_clipboard_image(&bmp);
            } else if let Some(clip) = cx.platform().clipboard_text()
                && !clip.trim().is_empty()
            {
                s_paste.paste_clipboard_text(&clip);
            } else {
                s_paste.show_interop_drawer.update(|v| *v = !*v);
            }
        }),
        Button::new(state.doc_export_format.map(|f| format!("Xuất: {}", f.label())))
            .on_clicked(move || s_fmt.cycle_export_format()),
        Button::new("Xuất…").on_clicked(move || s_export.pick_export_file()),
        Button::new(state.appearance.map(|a| format!("✦ {}", a.label())))
            .on_clicked(move || s_design.cycle_appearance()),
    ]
    .gap(6.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    let mut insert_row = lipos::row![
        Text::new("Chèn:")
            .font_size(12.5)
            .font_weight(FontWeight::SemiBold),
    ]
    .gap(5.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    for kind in InsertBlockKind::ALL {
        let st = state.clone();
        insert_row = insert_row.child(
            Button::new(kind.label())
                .font_size(12.5)
                .on_clicked(move || st.insert_block(kind)),
        );
    }
    insert_row = insert_row.child(
        Button::new("+ Ảnh…")
            .font_size(12.5)
            .on_clicked(move || s_img.pick_insert_image()),
    );

    FlexBox::column()
        .width(Length::Fill)
        .hug()
        .padding(8.0)
        .gap(6.0)
        .child(primary_row)
        .child(Divider::horizontal())
        .child(insert_row)
}
