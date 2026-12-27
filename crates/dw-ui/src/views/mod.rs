//! Root layout for Demen Office: 4-layer `Stack` (DropArea + workspace/fullscreen slides,
//! non-blocking timed Toast overlay, `CommandPalette` modal, unsaved-changes confirmation modal),
//! `MenuBar`, multi-tab bar, `Toolbar`, Search/Replace with match stepping, `Alert` diagnostics,
//! outline + editor `Splitter`, and official `StatusBar`.

use dw_doc::{DemenExportFormat, StorageMode};
use lipos::prelude::*;
use lipos::shortcuts::{KeyCombo, ShortcutPolicy};
use lipos::widgets::{
    Alert, AlertKind, Align, Badge, BadgeKind, Button, ButtonVariant, Card, CommandItem,
    CommandPalette, Decoration, Divider, DropArea, FlexBox, LineIcon, ScrollArea, ShortcutArea,
    Splitter, Stack, StatusBar, Text, TextEdit, Timer, TouchArea, When,
};

use crate::state::{DocViewMode, PendingConfirm, UiState};
use crate::templates::{DocTemplate, InsertBlockKind};
use crate::theme::AppearancePreset;

pub mod document;
pub mod menubar;
pub mod outline;
pub mod scroll;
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

    let office_inner = FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .gap(0.0)
        .child(menubar::view(state))
        .child(tabs::view(state))
        .child(Divider::horizontal())
        .child(toolbar::view(state))
        .child(search_bar_view(state))
        .child(recent_templates_drawer(state))
        .child(interop_drawer(state))
        .child(diag_banner(state))
        .item(FlexItem::grow(workspace, 1.0))
        .child(status_bar(state));

    let s_esc = state.clone();
    let s_f11 = state.clone();
    let mut office_shortcuts = ShortcutArea::new(office_inner);
    if let Some(esc) = KeyCombo::parse("Escape") {
        office_shortcuts =
            office_shortcuts.shortcut_with_policy(esc, ShortcutPolicy::Always, move || {
                s_esc.handle_global_escape();
            });
    }
    if let Some(f11) = KeyCombo::parse("F11") {
        office_shortcuts = office_shortcuts.shortcut(f11, move || {
            s_f11.toggle_slide_fullscreen();
        });
    }

    let s_drop = state.clone();
    let shell = FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .child(When::new(
            state.slide_presentation_fullscreen.clone(),
            slides::fullscreen_view(state),
        ))
        .child(When::new(
            state.slide_presentation_fullscreen.map(|fs| !*fs),
            office_shortcuts,
        ));

    let base_layer = DropArea::new(shell).on_drop(move |paths| {
        s_drop.handle_dropped_files(paths);
    });

    let s_timer = state.clone();
    let toast_timer = Timer::new(3800)
        .running(&state.toast_timer_running)
        .repeat(false)
        .on_triggered(move || s_timer.clear_toast());

    Stack::new()
        .width(Length::Fill)
        .height(Length::Fill)
        .child(base_layer)
        .child(toast_timer)
        .child(floating_toast_overlay(state))
        .child(command_palette_overlay(state))
        .child(confirm_modal_overlay(state))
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
    let s_next_enter = state.clone();
    let s_prev = state.clone();
    let s_next = state.clone();
    let s_sub = state.clone();
    let s_rep_one = state.clone();
    let s_rep_all = state.clone();
    let s_close = state.clone();

    When::new(
        &state.show_search_bar,
        Card::new(
            lipos::row![
                Text::new("Tìm:")
                    .font_size(12.5)
                    .font_weight(FontWeight::SemiBold),
                TextEdit::new(&state.search_query)
                    .focus_handle(&state.search_focus)
                    .placeholder("Từ khóa trong tài liệu… (Enter để nhảy tới)")
                    .width(Length::Fixed(230.0))
                    .on_edited(move |_| s_edit.update_search_matches())
                    .on_submitted(move |_| s_next_enter.step_search_match(1)),
                Button::new("↑")
                    .variant(ButtonVariant::Ghost)
                    .font_size(12.5)
                    .on_clicked(move || s_prev.step_search_match(-1)),
                Button::new("↓")
                    .variant(ButtonVariant::Ghost)
                    .font_size(12.5)
                    .on_clicked(move || s_next.step_search_match(1)),
                Badge::new(&state.search_status_label).kind(BadgeKind::Neutral),
                Text::new("Thay bằng:").font_size(12.5),
                TextEdit::new(&state.replace_query)
                    .placeholder("Nội dung thay thế…")
                    .width(Length::Fixed(190.0))
                    .on_submitted(move |_| s_sub.replace_next()),
                Button::new("Thay 1")
                    .variant(ButtonVariant::Outline)
                    .font_size(12.5)
                    .on_clicked(move || s_rep_one.replace_next()),
                Button::new("Thay tất cả")
                    .variant(ButtonVariant::Outline)
                    .font_size(12.5)
                    .on_clicked(move || s_rep_all.replace_all()),
                Button::new("Đóng")
                    .variant(ButtonVariant::Ghost)
                    .font_size(12.5)
                    .on_clicked(move || s_close.show_search_bar.set(false)),
            ]
            .gap(6.0)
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
                Button::new(tpl.title())
                    .variant(ButtonVariant::Outline)
                    .on_clicked(move || st.new_tab_from_template(tpl)),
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
            Button::new(path)
                .variant(ButtonVariant::Ghost)
                .on_clicked(move || st.open_file_in_tab(p_open.get().clone()))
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
                                    .variant(ButtonVariant::Ghost)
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
                Button::new("Chèn vào .demen")
                    .variant(ButtonVariant::Primary)
                    .on_clicked(move || s_paste.apply_smart_paste()),
                Button::new("Đóng")
                    .variant(ButtonVariant::Ghost)
                    .on_clicked(move || s_close.show_interop_drawer.set(false)),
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
                .placeholder("Bấm nút Chép Excel trên bảng tính để chép ngay vào Clipboard…"),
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
    let diag_text = state.doc_diagnostics.map(|m| {
        let items: Vec<String> = (0..m.len()).filter_map(|i| m.get(i)).collect();
        items.join(" · ")
    });
    When::new(
        state.doc_diagnostics.map(|m| !m.is_empty()),
        FlexBox::column()
            .width(Length::Fill)
            .hug()
            .padding(6.0)
            .child(
                Alert::new(diag_text)
                    .title("Cảnh báo công thức & tham chiếu")
                    .kind(AlertKind::Warning),
            ),
    )
}

/// Non-blocking floating toast notification anchored at bottom-right so it never shifts layout.
fn floating_toast_overlay(state: &UiState) -> impl IntoNode {
    let s_close_ok = state.clone();
    let s_close_err = state.clone();
    let has_msg = state.toast_message.map(|m| !m.is_empty());
    let is_err = state
        .toast_message
        .zip(&state.toast_is_error)
        .map(|(m, err)| !m.is_empty() && *err);
    let is_ok = state
        .toast_message
        .zip(&state.toast_is_error)
        .map(|(m, err)| !m.is_empty() && !*err);

    let err_card = Card::new(
        lipos::row![
            Badge::new("Lỗi").kind(BadgeKind::Error),
            Text::new(&state.toast_message)
                .font_size(12.5)
                .wrap(TextWrap::WordWrap),
            Button::new("×")
                .variant(ButtonVariant::Ghost)
                .font_size(12.5)
                .on_clicked(move || s_close_err.clear_toast()),
        ]
        .gap(8.0)
        .align_items(AlignItems::Center),
    )
    .padding(8.0);

    let ok_card = Card::new(
        lipos::row![
            Badge::new("✓").kind(BadgeKind::Success),
            Text::new(&state.toast_message)
                .font_size(12.5)
                .wrap(TextWrap::WordWrap),
            Button::new("×")
                .variant(ButtonVariant::Ghost)
                .font_size(12.5)
                .on_clicked(move || s_close_ok.clear_toast()),
        ]
        .gap(8.0)
        .align_items(AlignItems::Center),
    )
    .padding(8.0);

    When::new(
        has_msg,
        Align::new(
            FlexBox::column()
                .width(Length::Shrink)
                .hug()
                .padding(34.0)
                .child(When::new(is_err, err_card))
                .child(When::new(is_ok, ok_card)),
        )
        .horizontal(AlignItems::End)
        .vertical(AlignItems::End),
    )
}

/// Fuzzy-searchable `CommandPalette` modal (`Ctrl+K` / `Cmd+K`).
fn command_palette_overlay(state: &UiState) -> impl IntoNode {
    let mod_key = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };

    let commands = vec![
        CommandItem::new("Tạo tài liệu trống")
            .category("Tệp")
            .icon(LineIcon::Document)
            .shortcut(format!("{mod_key}+N")),
        CommandItem::new("Mở tệp .demen…")
            .category("Tệp")
            .icon(LineIcon::Folder)
            .shortcut(format!("{mod_key}+O")),
        CommandItem::new("Lưu tài liệu")
            .category("Tệp")
            .icon(LineIcon::Document)
            .shortcut(format!("{mod_key}+S")),
        CommandItem::new("Lưu thành…")
            .category("Tệp")
            .shortcut(format!("{mod_key}+Shift+S")),
        CommandItem::new("Nhập Word / Excel / PowerPoint / CSV…")
            .category("Tệp")
            .shortcut(format!("{mod_key}+I")),
        CommandItem::new("Tìm & Thay thế")
            .category("Soạn thảo")
            .icon(LineIcon::Search)
            .shortcut(format!("{mod_key}+F")),
        CommandItem::new("Hoàn tác")
            .category("Soạn thảo")
            .shortcut(format!("{mod_key}+Z")),
        CommandItem::new("Làm lại")
            .category("Soạn thảo")
            .shortcut(if cfg!(target_os = "macos") {
                "Cmd+Shift+Z"
            } else {
                "Ctrl+Y"
            }),
        CommandItem::new("Chèn Bảng tính công thức (Sheet)")
            .category("Chèn")
            .icon(LineIcon::Dashboard),
        CommandItem::new("Chèn Công thức Toán (LaTeX)").category("Chèn"),
        CommandItem::new("Chèn Biểu đồ dữ liệu (Chart)")
            .category("Chèn")
            .icon(LineIcon::Dashboard),
        CommandItem::new("Chèn Đồ thị hàm số (Plot)")
            .category("Chèn")
            .icon(LineIcon::Pulse),
        CommandItem::new("Chèn Sơ đồ quy trình (Diagram)")
            .category("Chèn")
            .icon(LineIcon::Blocks),
        CommandItem::new("Chèn Slide trình chiếu 16:9").category("Chèn"),
        CommandItem::new("Chèn Danh mục Tài liệu tham khảo")
            .category("Chèn")
            .icon(LineIcon::Document),
        CommandItem::new("Chèn ảnh vào .demen ZIP…")
            .category("Chèn")
            .icon(LineIcon::Image)
            .shortcut(format!("{mod_key}+Shift+P")),
        CommandItem::new("Chế độ Tài liệu")
            .category("Xem")
            .shortcut(format!("{mod_key}+1")),
        CommandItem::new("Chế độ Chia đôi (Mã nguồn | Tài liệu)")
            .category("Xem")
            .shortcut(format!("{mod_key}+2")),
        CommandItem::new("Chế độ Mã nguồn .demen")
            .category("Xem")
            .icon(LineIcon::Code)
            .shortcut(format!("{mod_key}+3")),
        CommandItem::new("Trình chiếu Slide 16:9 toàn màn hình")
            .category("Xem")
            .shortcut("F5"),
        CommandItem::new("Hiện / Ẩn thanh Mục lục")
            .category("Xem")
            .icon(LineIcon::Blocks)
            .shortcut(format!("{mod_key}+B")),
        CommandItem::new("Xuất PDF Tài liệu (A4)…").category("Xuất"),
        CommandItem::new("Xuất Word (.docx)…").category("Xuất"),
        CommandItem::new("Xuất Excel (.xlsx)…").category("Xuất"),
        CommandItem::new("Xuất PowerPoint (.pptx)…").category("Xuất"),
        CommandItem::new("Chuyển giao diện Paper Sáng")
            .category("Giao diện")
            .icon(LineIcon::Appearance),
        CommandItem::new("Chuyển giao diện Cellos Tối")
            .category("Giao diện")
            .icon(LineIcon::Appearance),
    ];

    let s_act = state.clone();
    let s_dis = state.clone();
    let s_scrim = state.clone();

    let palette = CommandPalette::new(Vec::<String>::new())
        .commands(commands)
        .query(&state.command_palette_query)
        .placeholder("Gõ tên lệnh, định dạng xuất, khối cần chèn…")
        .focus_handle(&state.command_palette_focus)
        .width(Length::Fixed(520.0))
        .height(Length::Fixed(340.0))
        .on_dismissed(move || s_dis.close_command_palette())
        .on_activated(move |idx| {
            s_act.close_command_palette();
            match idx {
                0 => s_act.new_tab_from_template(DocTemplate::Blank),
                1 => s_act.pick_open_file(),
                2 => s_act.save_current(),
                3 => s_act.pick_save_file(),
                4 => s_act.pick_import_file(),
                5 => s_act.open_search_bar(),
                6 => s_act.undo(),
                7 => s_act.redo(),
                8 => s_act.insert_block(InsertBlockKind::Sheet),
                9 => s_act.insert_block(InsertBlockKind::Math),
                10 => s_act.insert_block(InsertBlockKind::Chart),
                11 => s_act.insert_block(InsertBlockKind::Plot),
                12 => s_act.insert_block(InsertBlockKind::Diagram),
                13 => s_act.insert_block(InsertBlockKind::Slide),
                14 => s_act.insert_block(InsertBlockKind::References),
                15 => s_act.pick_insert_image(),
                16 => s_act.set_view_mode(DocViewMode::Document),
                17 => s_act.set_view_mode(DocViewMode::Split),
                18 => s_act.set_view_mode(DocViewMode::Source),
                19 => s_act.enter_slide_fullscreen(),
                20 => s_act.toggle_outline(),
                21 => {
                    s_act.doc_export_format.set(DemenExportFormat::PdfDoc);
                    s_act.pick_export_file();
                }
                22 => {
                    s_act.doc_export_format.set(DemenExportFormat::Docx);
                    s_act.pick_export_file();
                }
                23 => {
                    s_act.doc_export_format.set(DemenExportFormat::Xlsx);
                    s_act.pick_export_file();
                }
                24 => {
                    s_act.doc_export_format.set(DemenExportFormat::Pptx);
                    s_act.pick_export_file();
                }
                25 => s_act.set_appearance(AppearancePreset::PaperLight),
                26 => s_act.set_appearance(AppearancePreset::CellosDark),
                _ => {}
            }
        });

    let scrim = TouchArea::new(
        Decoration::new(FlexBox::column().width(Length::Fill).height(Length::Fill))
            .background(Color::rgba(0, 0, 0, 96)),
    )
    .on_tapped(move || s_scrim.close_command_palette());

    When::new(
        &state.show_command_palette,
        Stack::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .child(scrim)
            .child(
                Align::new(FlexBox::column().hug().padding(56.0).child(palette))
                    .horizontal(AlignItems::Center)
                    .vertical(AlignItems::Start),
            ),
    )
}

/// Modal confirmation dialog protecting unsaved changes on `Ctrl+W`, Tab `×`, and `Ctrl+Q`.
fn confirm_modal_overlay(state: &UiState) -> impl IntoNode {
    let title = state.pending_confirm.map(|c| match c {
        Some(PendingConfirm::CloseTab { title, .. }) => format!("Đóng \"{title}\"?"),
        Some(PendingConfirm::QuitApp { dirty_count }) => {
            format!("Thoát Demen ({dirty_count} thẻ chưa lưu)?")
        }
        None => String::new(),
    });
    let message = state.pending_confirm.map(|c| match c {
        Some(PendingConfirm::CloseTab { .. }) => {
            "Tài liệu này có thay đổi chưa lưu. Bạn muốn lưu trước khi đóng thẻ không?".to_owned()
        }
        Some(PendingConfirm::QuitApp { dirty_count }) => format!(
            "Hiện còn {dirty_count} tài liệu có thay đổi chưa lưu. Nếu thoát ngay, các thay đổi này sẽ bị mất."
        ),
        None => String::new(),
    });
    let is_close_tab = state
        .pending_confirm
        .map(|c| matches!(c, Some(PendingConfirm::CloseTab { .. })));
    let discard_label = state.pending_confirm.map(|c| match c {
        Some(PendingConfirm::QuitApp { .. }) => "Thoát không lưu".to_owned(),
        _ => "Đóng không lưu".to_owned(),
    });

    let s_cancel = state.clone();
    let s_discard = state.clone();
    let s_save = state.clone();
    let s_scrim = state.clone();

    let card = Card::new(
        FlexBox::column()
            .width(Length::Fixed(430.0))
            .hug()
            .gap(12.0)
            .child(
                Text::new(title)
                    .font_size(15.5)
                    .font_weight(FontWeight::SemiBold)
                    .wrap(TextWrap::WordWrap),
            )
            .child(Text::new(message).font_size(13.0).wrap(TextWrap::WordWrap))
            .child(
                lipos::row![
                    Button::new("Huỷ")
                        .variant(ButtonVariant::Outline)
                        .on_clicked(move || s_cancel.cancel_confirm()),
                    Button::new(discard_label)
                        .variant(ButtonVariant::Danger)
                        .on_clicked(move || s_discard.confirm_discard()),
                    When::new(
                        is_close_tab,
                        Button::new("Lưu & Đóng")
                            .variant(ButtonVariant::Primary)
                            .on_clicked(move || s_save.confirm_save_and_close()),
                    ),
                ]
                .gap(8.0)
                .align_items(AlignItems::Center),
            ),
    )
    .padding(16.0);

    let scrim = TouchArea::new(
        Decoration::new(FlexBox::column().width(Length::Fill).height(Length::Fill))
            .background(Color::rgba(0, 0, 0, 110)),
    )
    .on_tapped(move || s_scrim.cancel_confirm());

    When::new(
        state.pending_confirm.map(|c| c.is_some()),
        Stack::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .child(scrim)
            .child(Align::new(card)),
    )
}

fn status_bar(state: &UiState) -> impl IntoNode {
    let left_text = state
        .doc_path
        .zip(&state.doc_title)
        .zip(&state.doc_dirty)
        .zip(&state.doc_storage_mode)
        .map(|(((path, title), dirty), mode)| {
            let star = if *dirty { " *" } else { "" };
            let mode_str = match mode {
                StorageMode::PlainText => ".demen UTF-8",
                StorageMode::CompressedZip => ".demen ZIP",
            };
            match path {
                Some(p) => format!("{title}{star} ({p}) · {mode_str}"),
                None => format!("{title}{star} (Chưa lưu) · {mode_str}"),
            }
        });

    let right_text = state
        .appearance
        .zip(&state.doc_diagnostics)
        .map(|(preset, diags)| {
            let status = if diags.is_empty() {
                "✓ Hợp lệ".to_owned()
            } else {
                format!("⚠ {} cảnh báo", diags.len())
            };
            format!("{} · {status}", preset.label())
        });

    StatusBar::new()
        .left(left_text)
        .center(&state.doc_stats_line)
        .right(right_text)
}
