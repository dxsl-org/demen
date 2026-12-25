//! Root layout for Demen Office: DropArea, MenuBar, multi-tab bar, toolbar, Search/Replace bar,
//! drawers, outline + editor Splitter, toast banner, and bottom status bar.

use dw_doc::StorageMode;
use lipos::prelude::*;
use lipos::widgets::{
    Button, Card, Divider, DropArea, FlexBox, ScrollArea, Splitter, Text, TextEdit, When,
};

use crate::state::{DocViewMode, UiState};
use crate::templates::DocTemplate;

pub mod document;
pub mod menubar;
pub mod outline;
pub mod slides;
pub mod tabs;
pub mod toolbar;

/// Builds the top-level Demen Office desktop view.
pub fn root_view(state: &UiState) -> impl IntoNode {
    let with_outline = Splitter::new(outline::view(state), document_area(state))
        .ratio(0.19)
        .minimum(180.0, 480.0);

    let workspace = FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .child(When::new(
            state.show_outline.clone(),
            FlexBox::column()
                .width(Length::Fill)
                .height(Length::Fill)
                .flex_child(with_outline, 1.0),
        ))
        .child(When::new(
            state.show_outline.map(|on| !*on),
            document_area(state),
        ));

    let s_drop = state.clone();
    let office_col = FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .gap(0.0)
        .child(menubar::view(state))
        .child(tabs::view(state))
        .child(Divider::horizontal())
        .child(toolbar::view(state))
        .child(Divider::horizontal())
        .child(search_bar_view(state))
        .child(recent_templates_drawer(state))
        .child(interop_drawer(state))
        .child(diag_banner(state))
        .item(FlexItem::grow(workspace, 1.0))
        .child(toast_banner(state))
        .child(Divider::horizontal())
        .child(status_bar(state));

    let shell = FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .child(When::new(
            state.slide_presentation_fullscreen.clone(),
            slides::fullscreen_view(state),
        ))
        .child(When::new(
            state.slide_presentation_fullscreen.map(|fs| !*fs),
            office_col,
        ));

    DropArea::new(shell).on_drop(move |paths| {
        s_drop.handle_dropped_files(paths);
    })
}

fn document_area(state: &UiState) -> impl IntoNode {
    let is_doc = state.doc_view_mode.map(|m| *m == DocViewMode::Document);
    let is_split = state.doc_view_mode.map(|m| *m == DocViewMode::Split);
    let is_source = state.doc_view_mode.map(|m| *m == DocViewMode::Source);
    let is_slides = state.doc_view_mode.map(|m| *m == DocViewMode::Slides);

    FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .flex_child(
            FlexBox::column()
                .width(Length::Fill)
                .height(Length::Fill)
                .child(When::new(is_doc, document::doc_pane(state)))
                .child(When::new(is_split, document::split_pane(state)))
                .child(When::new(is_source, document::source_pane(state)))
                .child(When::new(is_slides, slides::view(state))),
            1.0,
        )
}

fn search_bar_view(state: &UiState) -> impl IntoNode {
    let s_edit = state.clone();
    let s_sub = state.clone();
    let s_rep_one = state.clone();
    let s_rep_all = state.clone();
    let s_close = state.clone();

    When::new(
        &state.show_search_bar,
        Card::new(
            lipos::row![
                Text::new("Tìm:").font_size(12.5).font_weight(FontWeight::SemiBold),
                TextEdit::new(&state.search_query)
                    .focus_handle(&state.search_focus)
                    .placeholder("Từ khóa trong tài liệu…")
                    .width(Length::Fixed(220.0))
                    .on_edited(move |_| s_edit.update_search_matches()),
                Text::new(state.search_match_count.map(|c| format!("{c} khớp"))).font_size(12.0),
                Text::new("Thay bằng:").font_size(12.5),
                TextEdit::new(&state.replace_query)
                    .placeholder("Nội dung thay thế…")
                    .width(Length::Fixed(200.0))
                    .on_submitted(move |_| s_sub.replace_next()),
                Button::new("Thay 1")
                    .font_size(12.5)
                    .on_clicked(move || s_rep_one.replace_next()),
                Button::new("Thay tất cả")
                    .font_size(12.5)
                    .on_clicked(move || s_rep_all.replace_all()),
                Button::new("Đóng")
                    .font_size(12.5)
                    .on_clicked(move || s_close.show_search_bar.set(false)),
            ]
            .gap(8.0)
            .wrap(FlexWrap::Wrap)
            .align_items(AlignItems::Center),
        )
        .padding(8.0),
    )
}

fn recent_templates_drawer(state: &UiState) -> impl IntoNode {
    let s_close = state.clone();
    let s_recent = state.clone();

    let mut tpl_col = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(6.0)
        .child(Text::new("Tạo thẻ mới từ mẫu .demen:").font_weight(FontWeight::SemiBold));

    for tpl in DocTemplate::ALL {
        let st = state.clone();
        tpl_col = tpl_col.child(
            lipos::row![
                Button::new(tpl.title()).on_clicked(move || st.new_tab_from_template(tpl)),
                Text::new(tpl.description())
                    .font_size(12.0)
                    .wrap(TextWrap::WordWrap),
            ]
            .gap(8.0)
            .wrap(FlexWrap::Wrap)
            .align_items(AlignItems::Center),
        );
    }

    let recent_col = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(4.0)
        .child(Text::new("Tệp mở gần đây:").font_weight(FontWeight::SemiBold))
        .child(When::new(
            state.recent_paths.map(|m| m.is_empty()),
            Text::new("Chưa có tệp gần đây. Kéo-thả hoặc bấm Mở… để mở tệp .demen.")
                .font_size(12.0),
        ))
        .repeat(&state.recent_paths, move |path: Signal<String>, _| {
            let st = s_recent.clone();
            let p_open = path.clone();
            Button::new(path).on_clicked(move || st.open_file_in_tab(p_open.get().clone()))
        });

    When::new(
        &state.show_recent_drawer,
        FlexBox::column()
            .width(Length::Fill)
            .height(Length::Fixed(195.0))
            .flex_child(
                Card::new(
                    FlexBox::column()
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .gap(6.0)
                        .item(FlexItem::grow(
                            ScrollArea::new(
                                Splitter::new(tpl_col, recent_col)
                                    .ratio(0.55)
                                    .minimum(260.0, 220.0),
                            ),
                            1.0,
                        ))
                        .child(
                            lipos::row![
                                Button::new("Đóng")
                                    .on_clicked(move || s_close.show_recent_drawer.set(false)),
                            ]
                            .gap(8.0),
                        ),
                )
                .padding(8.0),
                1.0,
            ),
    )
}

fn interop_drawer(state: &UiState) -> impl IntoNode {
    let s_paste = state.clone();
    let s_close = state.clone();

    let paste_col = FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .gap(6.0)
        .child(Text::new("Dán từ Excel (TSV) hoặc Word (HTML):").font_weight(FontWeight::SemiBold))
        .item(FlexItem::grow(
            TextEdit::new(&state.doc_paste_input)
                .multiline(true)
                .width(Length::Fill)
                .height(Length::Fill)
                .placeholder("Dán bảng TSV / HTML hoặc văn bản tại đây…"),
            1.0,
        ))
        .child(
            lipos::row![
                Button::new("Chèn vào .demen").on_clicked(move || s_paste.apply_smart_paste()),
                Button::new("Đóng").on_clicked(move || s_close.show_interop_drawer.set(false)),
            ]
            .gap(8.0),
        );

    let copy_col = FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .gap(6.0)
        .child(
            Text::new("TSV để dán sang Excel (giữ công thức =...):")
                .font_weight(FontWeight::SemiBold),
        )
        .item(FlexItem::grow(
            TextEdit::new(&state.doc_copy_tsv_output)
                .multiline(true)
                .width(Length::Fill)
                .height(Length::Fill)
                .placeholder("Bấm nút 📋 Chép Excel trên bảng tính để chép ngay vào Clipboard…"),
            1.0,
        ));

    When::new(
        &state.show_interop_drawer,
        FlexBox::column()
            .width(Length::Fill)
            .height(Length::Fixed(180.0))
            .flex_child(
                Card::new(
                    Splitter::new(paste_col, copy_col)
                        .ratio(0.5)
                        .minimum(260.0, 260.0),
                )
                .padding(8.0),
                1.0,
            ),
    )
}

fn diag_banner(state: &UiState) -> impl IntoNode {
    When::new(
        state.doc_diagnostics.map(|m| !m.is_empty()),
        Card::new(
            FlexBox::column()
                .width(Length::Fill)
                .hug()
                .gap(4.0)
                .child(
                    Text::new("⚠ Cảnh báo công thức & tham chiếu")
                        .font_weight(FontWeight::SemiBold),
                )
                .repeat(&state.doc_diagnostics, |msg: Signal<String>, _| {
                    Text::new(msg).font_size(12.0).wrap(TextWrap::WordWrap)
                }),
        )
        .padding(8.0),
    )
}

fn toast_banner(state: &UiState) -> impl IntoNode {
    let s_toast = state.clone();
    When::new(
        state.toast_message.map(|m| !m.is_empty()),
        Card::new(
            lipos::row![
                Text::new(&state.toast_message).wrap(TextWrap::WordWrap),
                Button::new("Đóng").on_clicked(move || s_toast.clear_toast()),
            ]
            .gap(8.0)
            .align_items(AlignItems::Center),
        )
        .padding(8.0),
    )
}

fn status_bar(state: &UiState) -> impl IntoNode {
    let file_info = state
        .doc_path
        .zip(&state.doc_title)
        .zip(&state.doc_dirty)
        .map(|((path, title), dirty)| {
            let star = if *dirty { " *" } else { "" };
            match path {
                Some(p) => format!("{title}{star} ({p})"),
                None => format!("{title}{star} (Chưa lưu)"),
            }
        });

    let storage_badge = state.doc_storage_mode.map(|mode| match mode {
        StorageMode::PlainText => ".demen (UTF-8)".to_owned(),
        StorageMode::CompressedZip => ".demen (ZIP nén)".to_owned(),
    });

    let design_badge = state.appearance.map(|a| format!("Giao diện: {}", a.label()));

    let diag_badge = state.doc_diagnostics.map(|m| {
        if m.is_empty() {
            "✓ Hợp lệ".to_owned()
        } else {
            format!("⚠ {} cảnh báo", m.len())
        }
    });

    lipos::row![
        Text::new(file_info).font_size(12.0),
        Text::new(storage_badge).font_size(12.0),
        Text::new(&state.doc_stats_line).font_size(12.0),
        Text::new(design_badge).font_size(12.0),
        Text::new(diag_badge)
            .font_size(12.0)
            .font_weight(FontWeight::SemiBold),
    ]
    .padding(6.0)
    .gap(14.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center)
}
