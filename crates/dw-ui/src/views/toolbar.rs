//! Office toolbar combining View Modes, Undo/Redo, Quick-Insert blocks, and Interop/Export.

use dw_doc::StoragePolicy;
use lipos::prelude::*;
use lipos::widgets::{Button, Divider, FlexBox, Text};

use crate::state::{DocViewMode, UiState};
use crate::templates::InsertBlockKind;

pub fn view(state: &UiState) -> impl IntoNode {
    let s_undo = state.clone();
    let s_redo = state.clone();
    let s_save = state.clone();
    let s_open = state.clone();
    let s_import = state.clone();
    let s_fmt = state.clone();
    let s_export = state.clone();
    let s_interop = state.clone();
    let s_outline = state.clone();
    let s_policy = state.clone();
    let s_theme = state.clone();

    let mut mode_row = lipos::row![].gap(4.0).align_items(AlignItems::Center);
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

    let policy_label = state.doc_storage_policy.map(|p| match p {
        StoragePolicy::Auto { threshold_bytes } => {
            format!("Nén tự động (≥{} KB)", threshold_bytes / 1024)
        }
        StoragePolicy::PlainText => "UTF-8 thuần".to_owned(),
        StoragePolicy::AlwaysCompressed => "Luôn nén ZIP".to_owned(),
    });

    let export_fmt_label = state
        .doc_export_format
        .map(|f| format!("Định dạng: {}", f.label()));

    let row1 = lipos::row![
        Button::new(state.show_outline.map(|on| {
            if *on { "☰ Ẩn mục lục" } else { "☰ Mục lục" }.to_owned()
        }))
        .on_clicked(move || s_outline.show_outline.update(|v| *v = !*v)),
        mode_row,
        Button::new("↶ Hoàn tác").on_clicked(move || s_undo.undo()),
        Button::new("↷ Làm lại").on_clicked(move || s_redo.redo()),
        Button::new("Mở…").on_clicked(move || s_open.pick_open_file()),
        Button::new("Lưu").on_clicked(move || s_save.save_current()),
        Button::new("Nhập Office…").on_clicked(move || s_import.pick_import_file()),
        Button::new(export_fmt_label).on_clicked(move || s_fmt.cycle_export_format()),
        Button::new("Xuất…").on_clicked(move || s_export.pick_export_file()),
        Button::new("Dán/Chép Excel·Word")
            .on_clicked(move || s_interop.show_interop_drawer.update(|v| *v = !*v)),
        Button::new(policy_label).on_clicked(move || s_policy.cycle_storage_policy()),
        Button::new(state.theme_mode.map(|m| format!("Giao diện: {}", m.label())))
            .on_clicked(move || s_theme.cycle_theme_mode()),
    ]
    .gap(6.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    let mut insert_row = lipos::row![
        Text::new("Chèn vào .demen:")
            .font_size(12.5)
            .font_weight(FontWeight::SemiBold),
    ]
    .gap(6.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    for kind in InsertBlockKind::ALL {
        let st = state.clone();
        insert_row = insert_row.child(Button::new(kind.label()).on_clicked(move || {
            st.insert_block(kind);
        }));
    }

    FlexBox::column()
        .width(Length::Fill)
        .hug()
        .padding(8.0)
        .gap(6.0)
        .child(row1)
        .child(Divider::horizontal())
        .child(insert_row)
}
