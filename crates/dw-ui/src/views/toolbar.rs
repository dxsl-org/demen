//! Native Lipos 0.5.0 Office toolbar: `Toolbar`, `SegmentedControl` view switcher,
//! `Dropdown` export format selector, `ButtonVariant` visual hierarchy, `LineIcon`s, and `Tooltip`s.

use dw_doc::DemenExportFormat;
use lipos::prelude::*;
use lipos::widgets::{
    Button, ButtonVariant, Dropdown, FlexBox, FlexItem, LineIcon, SegmentedControl, Space, Text,
    Toolbar, Tooltip,
};

use crate::state::{DocViewMode, UiState};
use crate::templates::InsertBlockKind;

pub fn view(state: &UiState) -> impl IntoNode {
    let s_outline = state.clone();
    let s_mode = state.clone();
    let s_undo = state.clone();
    let s_redo = state.clone();
    let s_save = state.clone();
    let s_find = state.clone();
    let s_cmd = state.clone();
    let s_paste = state.clone();
    let s_fmt = state.clone();
    let s_export = state.clone();
    let s_design = state.clone();
    let s_img = state.clone();

    let mode_labels: Vec<String> = DocViewMode::ALL
        .into_iter()
        .map(|m| m.label().to_owned())
        .collect();
    let mode_control = SegmentedControl::new(&state.view_mode_index, mode_labels)
        .on_changed(move |idx| s_mode.set_view_mode_index(idx));

    let export_labels: Vec<String> = DemenExportFormat::ALL
        .into_iter()
        .map(|f| f.label().to_owned())
        .collect();
    let export_dropdown = Dropdown::new(&state.export_format_label, export_labels)
        .width(Length::Fixed(172.0))
        .on_selected(move |picked| s_fmt.select_export_format_by_label(picked));

    let primary_bar = Toolbar::new()
        .padding(6.0)
        .gap(6.0)
        .child(Tooltip::new(
            Button::new(
                state
                    .show_outline
                    .map(|on| if *on { "" } else { "Mục lục" }.to_owned()),
            )
            .icon(LineIcon::Blocks)
            .variant(ButtonVariant::Ghost)
            .on_clicked(move || s_outline.toggle_outline()),
            "Hiện / Ẩn thanh Mục lục (Ctrl+B)",
        ))
        .child(mode_control)
        .child(Tooltip::new(
            Button::new("↶")
                .variant(ButtonVariant::Ghost)
                .on_clicked(move || s_undo.undo()),
            "Hoàn tác (Ctrl+Z)",
        ))
        .child(Tooltip::new(
            Button::new("↷")
                .variant(ButtonVariant::Ghost)
                .on_clicked(move || s_redo.redo()),
            "Làm lại (Ctrl+Y)",
        ))
        .child(Tooltip::new(
            Button::new("Lưu")
                .icon(LineIcon::Document)
                .variant(ButtonVariant::Primary)
                .on_clicked(move || s_save.save_current()),
            "Lưu tài liệu .demen (Ctrl+S)",
        ))
        .child(Tooltip::new(
            Button::new("Tìm")
                .icon(LineIcon::Search)
                .variant(ButtonVariant::Ghost)
                .on_clicked(move || {
                    if *s_find.show_search_bar.get() {
                        s_find.show_search_bar.set(false);
                    } else {
                        s_find.open_search_bar();
                    }
                }),
            "Tìm & Thay thế trong tài liệu (Ctrl+F)",
        ))
        .child(Tooltip::new(
            Button::new("Lệnh")
                .icon(LineIcon::Terminal)
                .variant(ButtonVariant::Outline)
                .on_clicked(move || s_cmd.open_command_palette()),
            "Mở bảng lệnh nhanh (Ctrl+K)",
        ))
        .child(Tooltip::new(
            Button::new("Dán")
                .variant(ButtonVariant::Ghost)
                .on_clicked_cx(move |cx, _| {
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
            "Dán thông minh ảnh / bảng Excel TSV / Word HTML",
        ))
        .item(FlexItem::grow(Space::new(0.0, 0.0), 1.0))
        .child(export_dropdown)
        .child(Tooltip::new(
            Button::new("Xuất…")
                .variant(ButtonVariant::Outline)
                .on_clicked(move || s_export.pick_export_file()),
            "Xuất tài liệu theo định dạng đã chọn",
        ))
        .child(Tooltip::new(
            Button::new(state.appearance.map(|a| a.label().to_owned()))
                .icon(LineIcon::Appearance)
                .variant(ButtonVariant::Ghost)
                .on_clicked(move || s_design.cycle_appearance()),
            "Chuyển nhanh bộ giao diện Cellos / Paper (Sáng/Tối)",
        ));

    let mut insert_bar = Toolbar::new().padding(5.0).gap(4.0).child(
        Text::new("Chèn:")
            .font_size(12.0)
            .font_weight(FontWeight::SemiBold),
    );

    for kind in InsertBlockKind::ALL {
        let st = state.clone();
        insert_bar = insert_bar.child(
            Button::new(kind.label())
                .variant(ButtonVariant::Ghost)
                .font_size(12.0)
                .on_clicked(move || st.insert_block(kind)),
        );
    }
    insert_bar = insert_bar.child(
        Button::new("+ Ảnh…")
            .icon(LineIcon::Image)
            .variant(ButtonVariant::Outline)
            .font_size(12.0)
            .on_clicked(move || s_img.pick_insert_image()),
    );

    FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(0.0)
        .child(primary_bar)
        .child(insert_bar)
}
