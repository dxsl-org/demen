//! Editorial centered `.demen` page canvas: `AnchoredScrollArea` jump-to-block scrolling,
//! rich `Markdown` prose, true in-place block editing with quick formatting bar, right-click
//! `ContextMenuArea` on blocks & spreadsheet cells, tabular aligned `Grid` sheets with Excel `fx`
//! navigation & 1-click column formatting, plus Split and Source modes.

use dw_doc::calc::col_to_letters;
use lipos::prelude::*;
use lipos::widgets::{
    Badge, BadgeKind, Button, ButtonVariant, Card, ContextMenuArea, Decoration, Divider, Fit,
    FlexBox, Grid, Image, Justify, Markdown, Menu, MenuItem, ScrollArea, Splitter, Text, TextEdit,
    TouchArea, When,
};

use crate::state::{DocViewMode, UiDocBlock, UiState};
use crate::templates::InsertBlockKind;
use crate::views::scroll::{AnchoredScrollArea, BlockAnchor};

pub fn doc_pane(state: &UiState) -> impl IntoNode {
    let formula_bar = formula_bar_view(state);
    let selection_bar = selected_block_bar_view(state);

    let s_blocks = state.clone();
    let block_list = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(12.0)
        .repeat(&state.doc_blocks, move |block: Signal<UiDocBlock>, _| {
            doc_block_item(s_blocks.clone(), block)
        })
        .child(frontmatter_bibliography_card(state))
        .child(Divider::horizontal())
        .child(quick_append_strip(state));

    let page_bg = state
        .appearance
        .zip(&state.system_palette)
        .map(|(preset, sys)| Paint::Solid(preset.page_surface(*sys)));
    let page_border = state
        .appearance
        .zip(&state.system_palette)
        .map(|(preset, sys)| preset.subtle_border(*sys));
    let shadow_color = state
        .appearance
        .zip(&state.system_palette)
        .map(|(preset, sys)| {
            if preset.is_dark(*sys) {
                Color::rgba(0, 0, 0, 120)
            } else {
                Color::rgba(0x16, 0x17, 0x1A, 18)
            }
        });

    let centered_page = Decoration::new(block_list)
        .background(page_bg)
        .border_width(1.0)
        .border_color(page_border)
        .border_radius(10.0)
        .padding(28.0)
        .drop_shadow_color(shadow_color)
        .drop_shadow_blur(16.0)
        .drop_shadow_offset_y(4.0);

    let sheet_scroll = AnchoredScrollArea::new(
        FlexBox::row()
            .width(Length::Fill)
            .hug()
            .justify(Justify::Center)
            .padding(20.0)
            .item(FlexItem::grow(centered_page, 1.0).max_size(900.0)),
        state.doc_block_anchors.clone(),
        state.doc_scroll_to_block.clone(),
        state.doc_scroll_offset.clone(),
    );

    FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .child(formula_bar)
        .child(selection_bar)
        .item(FlexItem::grow(sheet_scroll, 1.0))
}

fn formula_bar_view(state: &UiState) -> impl IntoNode {
    let s_submit = state.clone();
    let s_apply = state.clone();
    let s_close = state.clone();
    let s_left = state.clone();
    let s_up = state.clone();
    let s_down = state.clone();
    let s_right = state.clone();
    let s_fmt_auto = state.clone();
    let s_fmt_vnd = state.clone();
    let s_fmt_usd = state.clone();
    let s_fmt_pct = state.clone();
    let s_fmt_int = state.clone();
    let s_fmt_num = state.clone();
    let s_del_col = state.clone();

    let fmt_buttons = lipos::row![
        Text::new(state.doc_editing_cell.map(|c| {
            c.as_ref()
                .map(|x| format!("Cột {}:", x.col_letter))
                .unwrap_or_default()
        }))
        .font_size(12.0),
        format_pill("Tự động", None, s_fmt_auto),
        format_pill("VND ₫", Some("vnd"), s_fmt_vnd),
        format_pill("USD $", Some("usd"), s_fmt_usd),
        format_pill("%", Some("pct1"), s_fmt_pct),
        format_pill("Nguyên", Some("int"), s_fmt_int),
        format_pill("0,00", Some("num2"), s_fmt_num),
        Button::new("- Xóa cột")
            .variant(ButtonVariant::Danger)
            .font_size(12.0)
            .on_clicked(move || {
                if let Some(target) = s_del_col.doc_editing_cell.get().clone() {
                    s_del_col.delete_column(&target.sheet_id, target.col);
                }
            }),
    ]
    .gap(5.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    When::new(
        state.doc_editing_cell.map(|c| c.is_some()),
        Card::new(
            FlexBox::column()
                .width(Length::Fill)
                .hug()
                .gap(6.0)
                .child(
                    lipos::row![
                        Badge::new("fx").kind(BadgeKind::Accent),
                        Badge::new(state.doc_editing_cell.map(|c| {
                            c.as_ref()
                                .map(|x| x.coord_label.clone())
                                .unwrap_or_default()
                        }))
                        .kind(BadgeKind::Neutral),
                        TextEdit::new(&state.doc_cell_formula)
                            .focus_handle(&state.formula_focus)
                            .placeholder(
                                "Giá trị hoặc công thức (=SUM(B2:B3)) · Enter để lưu & xuống dòng"
                            )
                            .width(Length::Fixed(340.0))
                            .on_submitted(move |_| s_submit.apply_cell_edit_and_advance()),
                        Button::new("Áp dụng ↵")
                            .variant(ButtonVariant::Primary)
                            .on_clicked(move || s_apply.apply_cell_edit_and_advance()),
                        Button::new("←")
                            .variant(ButtonVariant::Ghost)
                            .font_size(12.5)
                            .on_clicked(move || s_left.move_active_cell(0, -1)),
                        Button::new("↑")
                            .variant(ButtonVariant::Ghost)
                            .font_size(12.5)
                            .on_clicked(move || s_up.move_active_cell(-1, 0)),
                        Button::new("↓")
                            .variant(ButtonVariant::Ghost)
                            .font_size(12.5)
                            .on_clicked(move || s_down.move_active_cell(1, 0)),
                        Button::new("→")
                            .variant(ButtonVariant::Ghost)
                            .font_size(12.5)
                            .on_clicked(move || s_right.move_active_cell(0, 1)),
                        Button::new("Huỷ (Esc)")
                            .variant(ButtonVariant::Ghost)
                            .on_clicked(move || s_close.doc_editing_cell.set(None)),
                    ]
                    .gap(6.0)
                    .wrap(FlexWrap::Wrap)
                    .align_items(AlignItems::Center),
                )
                .child(fmt_buttons),
        )
        .padding(8.0),
    )
}

fn format_pill(label: &'static str, spec: Option<&'static str>, st: UiState) -> impl IntoNode {
    Button::new(label)
        .variant(ButtonVariant::Ghost)
        .font_size(12.0)
        .on_clicked(move || {
            if let Some(target) = st.doc_editing_cell.get().clone() {
                st.set_column_format(&target.sheet_id, target.col, spec);
            }
        })
}

/// True in-place Markdown/Demen block editor rendered directly inside the block's slot on the page.
fn inplace_block_editor_card(
    state: &UiState,
    block_index: usize,
    edit_label: String,
) -> impl IntoNode {
    let s_bold = state.clone();
    let s_italic = state.clone();
    let s_math = state.clone();
    let s_expr = state.clone();
    let s_ref = state.clone();
    let s_cite = state.clone();
    let s_list = state.clone();
    let s_sub = state.clone();
    let s_apply = state.clone();
    let s_cancel = state.clone();
    let s_del = state.clone();

    let save_hint = if cfg!(target_os = "macos") {
        "Cmd+Enter để lưu · Esc huỷ"
    } else {
        "Ctrl+Enter để lưu · Esc huỷ"
    };

    let format_strip = lipos::row![
        Badge::new(format!("✎ {edit_label}")).kind(BadgeKind::Accent),
        Button::new("B Đậm")
            .variant(ButtonVariant::Ghost)
            .font_size(11.5)
            .on_clicked(move || s_bold.append_draft_snippet("**chữ đậm**")),
        Button::new("I Nghiêng")
            .variant(ButtonVariant::Ghost)
            .font_size(11.5)
            .on_clicked(move || s_italic.append_draft_snippet("*chữ nghiêng*")),
        Button::new("∑ Toán")
            .variant(ButtonVariant::Ghost)
            .font_size(11.5)
            .on_clicked(move || s_math.append_draft_snippet("$a^2 + b^2 = c^2$")),
        Button::new("{{}} Biểu thức")
            .variant(ButtonVariant::Ghost)
            .font_size(11.5)
            .on_clicked(move || s_expr.append_draft_snippet("{{=100+200 | num0}}")),
        Button::new("@ Tham chiếu")
            .variant(ButtonVariant::Ghost)
            .font_size(11.5)
            .on_clicked(move || s_ref.append_draft_snippet("@tbl:q3")),
        Button::new("[@] Trích dẫn")
            .variant(ButtonVariant::Ghost)
            .font_size(11.5)
            .on_clicked(move || s_cite.append_draft_snippet("[@src-01]")),
        Button::new("• Danh sách")
            .variant(ButtonVariant::Ghost)
            .font_size(11.5)
            .on_clicked(move || s_list.append_draft_snippet("\n- Mục mới")),
    ]
    .gap(4.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    let border_c = state
        .appearance
        .zip(&state.system_palette)
        .map(|(preset, sys)| preset.accent_color(*sys));
    let bg_c = state
        .appearance
        .zip(&state.system_palette)
        .map(|(preset, sys)| Paint::Solid(preset.card_surface(*sys)));

    Decoration::new(
        FlexBox::column()
            .width(Length::Fill)
            .hug()
            .gap(8.0)
            .child(format_strip)
            .child(
                TextEdit::new(&state.doc_block_draft)
                    .focus_handle(&state.block_editor_focus)
                    .multiline(true)
                    .width(Length::Fill)
                    .height(Length::Fixed(136.0))
                    .on_submitted(move |_| s_sub.apply_block_edit()),
            )
            .child(
                lipos::row![
                    Button::new("Lưu khối")
                        .variant(ButtonVariant::Primary)
                        .font_size(12.5)
                        .on_clicked(move || s_apply.apply_block_edit()),
                    Button::new("Huỷ")
                        .variant(ButtonVariant::Outline)
                        .font_size(12.5)
                        .on_clicked(move || s_cancel.cancel_block_edit()),
                    Button::new("Xóa khối")
                        .variant(ButtonVariant::Danger)
                        .font_size(12.5)
                        .on_clicked(move || s_del.delete_block_at(block_index)),
                    Text::new(save_hint).font_size(11.5),
                ]
                .gap(8.0)
                .wrap(FlexWrap::Wrap)
                .align_items(AlignItems::Center),
            ),
    )
    .background(bg_c)
    .border_color(border_c)
    .border_width(1.5)
    .border_radius(8.0)
    .padding(10.0)
}

fn selected_block_bar_view(state: &UiState) -> impl IntoNode {
    let s_edit = state.clone();
    let s_up = state.clone();
    let s_dn = state.clone();
    let s_del = state.clone();
    let s_clear = state.clone();

    let visible = state
        .doc_selected_block
        .zip(&state.doc_editing_block)
        .map(|(sel, edit)| sel.is_some() && edit.is_none());

    When::new(
        visible,
        Card::new(
            lipos::row![
                Badge::new(state.doc_selected_block.map(|sel| {
                    match sel {
                        Some(idx) => format!("Khối #{}", idx + 1),
                        None => String::new(),
                    }
                }))
                .kind(BadgeKind::Neutral),
                Text::new("(nhấp đúp hoặc chuột phải để thao tác)").font_size(12.0),
                Button::new("✎ Sửa")
                    .variant(ButtonVariant::Outline)
                    .font_size(12.5)
                    .on_clicked(move || s_edit.edit_selected_block()),
                Button::new("↑ Lên")
                    .variant(ButtonVariant::Ghost)
                    .font_size(12.5)
                    .on_clicked(move || {
                        if let Some(idx) = *s_up.doc_selected_block.get() {
                            s_up.move_block_by(idx, -1);
                        }
                    }),
                Button::new("↓ Xuống")
                    .variant(ButtonVariant::Ghost)
                    .font_size(12.5)
                    .on_clicked(move || {
                        if let Some(idx) = *s_dn.doc_selected_block.get() {
                            s_dn.move_block_by(idx, 1);
                        }
                    }),
                Button::new("× Xóa khối")
                    .variant(ButtonVariant::Danger)
                    .font_size(12.5)
                    .on_clicked(move || {
                        if let Some(idx) = *s_del.doc_selected_block.get() {
                            s_del.delete_block_at(idx);
                        }
                    }),
                Button::new("Bỏ chọn")
                    .variant(ButtonVariant::Ghost)
                    .font_size(12.5)
                    .on_clicked(move || s_clear.select_block(None)),
            ]
            .gap(6.0)
            .wrap(FlexWrap::Wrap)
            .align_items(AlignItems::Center),
        )
        .padding(6.0),
    )
}

pub fn source_pane(state: &UiState) -> impl IntoNode {
    let s_edit = state.clone();
    let field = TextEdit::new(&state.doc_source)
        .multiline(true)
        .width(Length::Fill)
        .height(Length::Fill)
        .placeholder("Nhập nội dung Markdown mở rộng .demen…")
        .on_edited(move |_| s_edit.on_source_edited());

    FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(8.0)
        .item(FlexItem::grow(field, 1.0))
}

pub fn split_pane(state: &UiState) -> impl IntoNode {
    let splitter = Splitter::new(source_pane(state), doc_pane(state))
        .ratio(0.42)
        .minimum(260.0, 360.0);

    FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .item(FlexItem::grow(splitter, 1.0))
}

fn quick_append_strip(state: &UiState) -> impl IntoNode {
    let quick = [
        InsertBlockKind::Paragraph,
        InsertBlockKind::Sheet,
        InsertBlockKind::Math,
        InsertBlockKind::Chart,
        InsertBlockKind::Slide,
    ];
    let mut row = lipos::row![
        Text::new("Thêm vào cuối trang:")
            .font_size(12.0)
            .font_weight(FontWeight::SemiBold),
    ]
    .gap(5.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    for kind in quick {
        let st = state.clone();
        row = row.child(
            Button::new(kind.label())
                .variant(ButtonVariant::Ghost)
                .font_size(12.0)
                .on_clicked(move || st.insert_block(kind)),
        );
    }
    row
}

fn block_context_menu(
    state: &UiState,
    block_index: usize,
    edit_label: String,
    raw_source: String,
) -> Menu {
    let s_edit = state.clone();
    let s_para = state.clone();
    let s_sheet = state.clone();
    let s_up = state.clone();
    let s_dn = state.clone();
    let s_del = state.clone();
    Menu::new("Khối")
        .item(MenuItem::new("Sửa khối này").on_activated(move || {
            s_edit.start_block_edit(block_index, edit_label.clone(), raw_source.clone());
        }))
        .item(
            MenuItem::new("Chèn đoạn văn bên dưới").on_activated(move || {
                s_para.select_block(Some(block_index));
                s_para.insert_block(InsertBlockKind::Paragraph);
            }),
        )
        .item(
            MenuItem::new("Chèn bảng tính bên dưới").on_activated(move || {
                s_sheet.select_block(Some(block_index));
                s_sheet.insert_block(InsertBlockKind::Sheet);
            }),
        )
        .separator()
        .item(MenuItem::new("Di chuyển lên").on_activated(move || {
            s_up.move_block_by(block_index, -1);
        }))
        .item(MenuItem::new("Di chuyển xuống").on_activated(move || {
            s_dn.move_block_by(block_index, 1);
        }))
        .separator()
        .item(MenuItem::new("Xóa khối").on_activated(move || {
            s_del.delete_block_at(block_index);
        }))
}

fn selectable_block(
    state: &UiState,
    block_index: usize,
    edit_label: String,
    raw_source: String,
    inner: impl IntoNode,
) -> impl IntoNode {
    let hovered = Signal::new(false);
    let bg_sig = state
        .doc_selected_block
        .zip(&hovered)
        .zip(&state.appearance)
        .zip(&state.system_palette)
        .map(move |(((sel, hov), preset), sys)| {
            if *sel == Some(block_index) {
                Paint::Solid(preset.selection_tint(*sys))
            } else if *hov {
                Paint::Solid(preset.hover_tint(*sys))
            } else {
                Paint::Solid(Color::TRANSPARENT)
            }
        });

    let border_w = state
        .doc_selected_block
        .map(move |sel| if *sel == Some(block_index) { 1.5 } else { 0.0 });
    let border_c = state
        .appearance
        .zip(&state.system_palette)
        .map(|(preset, sys)| preset.accent_color(*sys));

    let frame = Decoration::new(inner)
        .background(bg_sig)
        .border_width(border_w)
        .border_color(border_c)
        .border_radius(6.0)
        .padding(8.0);

    let s_tap = state.clone();
    let s_dbl = state.clone();
    let lbl = edit_label.clone();
    let raw = raw_source.clone();

    let touch = TouchArea::new(frame)
        .has_hover(hovered)
        .mouse_cursor(CursorIcon::Pointer)
        .on_tapped(move || s_tap.select_block(Some(block_index)))
        .on_double_tapped(move || {
            s_dbl.start_block_edit(block_index, lbl.clone(), raw.clone());
        });

    let menu = block_context_menu(state, block_index, edit_label, raw_source);
    FlexBox::column()
        .width(Length::Fill)
        .hug()
        .child(ContextMenuArea::new(touch, menu))
}

fn doc_block_item(state: UiState, block: Signal<UiDocBlock>) -> impl IntoNode {
    let blk = block.get().clone();
    let block_index = blk.block_index();
    let edit_label = blk.edit_label();
    let is_editing = state
        .doc_editing_block
        .map(move |e| e.as_ref().is_some_and(|x| x.block_index == block_index));
    let is_not_editing = state
        .doc_editing_block
        .map(move |e| !e.as_ref().is_some_and(|x| x.block_index == block_index));

    let normal_view: Box<dyn lipos::node::Node> = match blk {
        UiDocBlock::Heading {
            block_index,
            raw_source,
            level,
            text,
            slide_marker,
        } => {
            let size = match level {
                1 => 27.0,
                2 => 20.5,
                3 => 17.0,
                _ => 15.0,
            };
            let display = if slide_marker {
                format!("{text}  · [Slide]")
            } else {
                text
            };
            let content = FlexBox::column().width(Length::Fill).hug().child(
                Text::new(display)
                    .font_size(size)
                    .font_weight(FontWeight::SemiBold)
                    .wrap(TextWrap::WordWrap),
            );
            selectable_block(
                &state,
                block_index,
                format!("Tiêu đề H{level}"),
                raw_source,
                content,
            )
            .into_node()
        }
        UiDocBlock::Paragraph {
            block_index,
            raw_source,
            text,
        } => {
            let st_img = state.clone();
            let content = FlexBox::column().width(Length::Fill).hug().child(
                Markdown::new(text)
                    .image_resolver(move |src| Value::constant(st_img.resolve_asset_bitmap(src))),
            );
            selectable_block(
                &state,
                block_index,
                "Đoạn văn bản".to_owned(),
                raw_source,
                content,
            )
            .into_node()
        }
        UiDocBlock::Sheet {
            block_index,
            raw_source,
            id,
            title,
            headers,
            rows,
        } => sheet_card(
            state.clone(),
            block_index,
            raw_source,
            id,
            title,
            headers,
            rows,
        )
        .into_node(),
        UiDocBlock::Visual {
            block_index,
            raw_source,
            id,
            kind,
            title,
            bitmap,
            width,
            height,
            error,
        } => {
            let content = visual_content(&id, &kind, title, bitmap, width, height, error);
            selectable_block(&state, block_index, id, raw_source, content).into_node()
        }
        UiDocBlock::Code {
            block_index,
            raw_source,
            lang,
            body,
        } => {
            let content = Card::new(
                FlexBox::column()
                    .width(Length::Fill)
                    .hug()
                    .gap(4.0)
                    .child(
                        Text::new(lang.clone())
                            .font_size(11.5)
                            .font_weight(FontWeight::SemiBold),
                    )
                    .child(Text::new(body).font_size(12.5).wrap(TextWrap::WordWrap)),
            )
            .padding(10.0);
            selectable_block(
                &state,
                block_index,
                format!("Khối mã {lang}"),
                raw_source,
                content,
            )
            .into_node()
        }
        UiDocBlock::SlideRef {
            block_index,
            raw_source,
            slide_index,
            title,
            layout,
        } => {
            let st_play = state.clone();
            let card_bg = state
                .appearance
                .zip(&state.system_palette)
                .map(|(p, s)| Paint::Solid(p.card_surface(*s)));
            let card_border = state
                .appearance
                .zip(&state.system_palette)
                .map(|(p, s)| p.subtle_border(*s));

            let s_tap = state.clone();
            let s_dbl = state.clone();
            let raw_dbl = raw_source.clone();
            let info_touch = TouchArea::new(
                FlexBox::column().width(Length::Fill).hug().child(
                    Text::new(format!(
                        "🎞 Slide #{}: {} ({layout})",
                        slide_index + 1,
                        title
                    ))
                    .font_weight(FontWeight::SemiBold)
                    .wrap(TextWrap::WordWrap),
                ),
            )
            .mouse_cursor(CursorIcon::Pointer)
            .on_tapped(move || s_tap.select_block(Some(block_index)))
            .on_double_tapped(move || {
                s_dbl.start_block_edit(
                    block_index,
                    format!("Slide #{}", slide_index + 1),
                    raw_dbl.clone(),
                );
            });

            let menu = block_context_menu(
                &state,
                block_index,
                format!("Slide #{}", slide_index + 1),
                raw_source,
            );

            ContextMenuArea::new(
                Decoration::new(
                    FlexBox::row()
                        .width(Length::Fill)
                        .hug()
                        .gap(10.0)
                        .align_items(AlignItems::Center)
                        .item(FlexItem::grow(info_touch, 1.0))
                        .child(
                            Button::new("▶ Trình chiếu")
                                .variant(ButtonVariant::Outline)
                                .on_clicked(move || {
                                    st_play.doc_active_slide.set(slide_index);
                                    st_play.set_view_mode(DocViewMode::Slides);
                                }),
                        ),
                )
                .background(card_bg)
                .border_color(card_border)
                .border_width(1.0)
                .border_radius(8.0)
                .padding(10.0),
                menu,
            )
            .into_node()
        }
        UiDocBlock::References {
            block_index,
            raw_source,
            title,
            items,
        } => {
            let mut col = FlexBox::column()
                .width(Length::Fill)
                .hug()
                .gap(5.0)
                .child(
                    Text::new(format!("📚 {title}"))
                        .font_size(15.5)
                        .font_weight(FontWeight::SemiBold),
                )
                .child(Divider::horizontal());
            for item in items {
                col = col.child(Text::new(item).font_size(12.5).wrap(TextWrap::WordWrap));
            }
            let card = Card::new(col).padding(12.0);
            selectable_block(&state, block_index, title, raw_source, card).into_node()
        }
        UiDocBlock::ThematicBreak {
            block_index,
            raw_source,
        } => {
            let content = FlexBox::column()
                .width(Length::Fill)
                .hug()
                .padding(6.0)
                .child(Divider::horizontal());
            selectable_block(
                &state,
                block_index,
                "Đường phân cách".to_owned(),
                raw_source,
                content,
            )
            .into_node()
        }
    };

    let wrapped = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .child(When::new(
            is_editing,
            inplace_block_editor_card(&state, block_index, edit_label),
        ))
        .child(When::new(is_not_editing, normal_view));

    BlockAnchor::new(block_index, state.doc_block_anchors.clone(), wrapped)
}

fn cell_context_menu(
    state: &UiState,
    block_index: usize,
    sheet_id: String,
    row_1based: usize,
    col: usize,
    raw: String,
) -> Menu {
    let col_letter = col_to_letters(col);
    let s_edit = state.clone();
    let sid_edit = sheet_id.clone();
    let raw_edit = raw;

    let s_above = state.clone();
    let sid_above = sheet_id.clone();

    let s_below = state.clone();
    let sid_below = sheet_id.clone();

    let s_del_row = state.clone();
    let sid_del_row = sheet_id.clone();

    let s_del_col = state.clone();
    let sid_del_col = sheet_id.clone();

    let s_copy = state.clone();
    let sid_copy = sheet_id.clone();

    let mut fmt_sub = Menu::new(format!("Định dạng cột {col_letter}"));
    for (label, spec) in [
        ("Tự động", None),
        ("Tiền VND ₫", Some("vnd")),
        ("Tiền USD $", Some("usd")),
        ("Phần trăm %", Some("pct1")),
        ("Số nguyên", Some("int")),
        ("Thập phân 0,00", Some("num2")),
    ] {
        let st = state.clone();
        let sid = sheet_id.clone();
        fmt_sub = fmt_sub.item(MenuItem::new(label).on_activated(move || {
            st.set_column_format(&sid, col, spec);
        }));
    }

    let mut menu = Menu::new("Ô bảng tính").item(
        MenuItem::new(format!("Sửa ô {col_letter}{row_1based}")).on_activated(move || {
            s_edit.select_block(Some(block_index));
            s_edit.select_cell(sid_edit.clone(), row_1based, col, raw_edit.clone());
        }),
    );

    if row_1based >= 2 {
        menu = menu
            .separator()
            .item(MenuItem::new("Chèn dòng phía trên").on_activated(move || {
                s_above.insert_row_at(&sid_above, row_1based);
            }))
            .item(MenuItem::new("Chèn dòng phía dưới").on_activated(move || {
                s_below.insert_row_at(&sid_below, row_1based + 1);
            }))
            .item(
                MenuItem::new(format!("Xóa dòng {row_1based}")).on_activated(move || {
                    s_del_row.delete_row(&sid_del_row, row_1based);
                }),
            );
    }

    menu.separator()
        .submenu(fmt_sub)
        .item(
            MenuItem::new(format!("Xóa cột {col_letter}")).on_activated(move || {
                s_del_col.delete_column(&sid_del_col, col);
            }),
        )
        .separator()
        .item(
            MenuItem::new("Trích xuất TSV sang Excel").on_activated(move || {
                s_copy.copy_sheet_tsv(sid_copy.clone(), true);
            }),
        )
}

#[allow(clippy::too_many_arguments)]
fn tabular_cell(
    state: &UiState,
    block_index: usize,
    sheet_id: String,
    row_1based: usize,
    col: usize,
    raw_click: String,
    display: String,
    is_header: bool,
    is_numeric: bool,
    is_error: bool,
) -> impl IntoNode {
    let hovered = Signal::new(false);
    let sid_bg = sheet_id.clone();
    let sid_border = sheet_id.clone();

    let bg = state
        .doc_editing_cell
        .zip(&hovered)
        .zip(&state.appearance)
        .zip(&state.system_palette)
        .map(move |(((sel, hov), p), s)| {
            let active = sel
                .as_ref()
                .is_some_and(|x| x.sheet_id == sid_bg && x.row == row_1based && x.col == col);
            if active {
                Paint::Solid(p.selection_tint(*s))
            } else if is_error {
                Paint::Solid(Color::rgba(0xC0, 0x39, 0x2B, 34))
            } else if *hov {
                Paint::Solid(p.hover_tint(*s))
            } else if is_header {
                Paint::Solid(p.card_surface(*s))
            } else {
                Paint::Solid(p.page_surface(*s))
            }
        });

    let border_c = state
        .doc_editing_cell
        .zip(&state.appearance)
        .zip(&state.system_palette)
        .map(move |((sel, p), s)| {
            let active = sel
                .as_ref()
                .is_some_and(|x| x.sheet_id == sid_border && x.row == row_1based && x.col == col);
            if active {
                p.accent_color(*s)
            } else {
                p.subtle_border(*s)
            }
        });

    let sid_bw = sheet_id.clone();
    let border_w = state.doc_editing_cell.map(move |sel| {
        if sel
            .as_ref()
            .is_some_and(|x| x.sheet_id == sid_bw && x.row == row_1based && x.col == col)
        {
            1.6
        } else {
            0.8
        }
    });

    let txt = if is_header {
        Text::new(display)
            .font_size(12.5)
            .font_weight(FontWeight::SemiBold)
    } else {
        Text::new(display).font_size(13.0)
    };

    let justify = if is_numeric && !is_header {
        Justify::End
    } else {
        Justify::Start
    };

    let cell_inner = Decoration::new(
        FlexBox::row()
            .width(Length::Fill)
            .hug()
            .justify(justify)
            .align_items(AlignItems::Center)
            .child(txt),
    )
    .background(bg)
    .border_color(border_c)
    .border_width(border_w)
    .border_radius(4.0)
    .padding(6.0);

    let st_tap = state.clone();
    let sid_tap = sheet_id.clone();
    let raw_tap = raw_click.clone();
    let touch = TouchArea::new(cell_inner)
        .has_hover(hovered)
        .mouse_cursor(CursorIcon::Pointer)
        .on_tapped(move || {
            st_tap.select_block(Some(block_index));
            st_tap.select_cell(sid_tap.clone(), row_1based, col, raw_tap.clone());
        });

    let menu = cell_context_menu(state, block_index, sheet_id, row_1based, col, raw_click);
    ContextMenuArea::new(touch, menu)
}

fn sheet_card(
    state: UiState,
    block_index: usize,
    raw_source: String,
    sheet_id: String,
    title: Option<String>,
    headers: Vec<String>,
    rows: Vec<Vec<crate::document_engine::SheetCellView>>,
) -> FlexBox {
    let header_title = match title {
        Some(t) => format!("📊 {t}  ({sheet_id})"),
        None => format!("📊 Bảng tính {sheet_id}"),
    };

    let s_sel = state.clone();
    let s_add_row = state.clone();
    let s_add_col = state.clone();
    let s_del_row = state.clone();
    let s_del_col = state.clone();
    let s_copy = state.clone();
    let s_edit = state.clone();
    let sid_add_row = sheet_id.clone();
    let sid_add_col = sheet_id.clone();
    let sid_del_row = sheet_id.clone();
    let sid_del_col = sheet_id.clone();
    let sid_copy = sheet_id.clone();
    let sid_edit = sheet_id.clone();
    let raw_menu = raw_source.clone();
    let next_col_label = format!("Cột {}", headers.len() + 1);

    let bar = lipos::row![
        Button::new(header_title)
            .variant(ButtonVariant::Ghost)
            .font_weight(FontWeight::SemiBold)
            .on_clicked(move || s_sel.select_block(Some(block_index))),
        Button::new("+ Dòng")
            .variant(ButtonVariant::Ghost)
            .font_size(12.0)
            .on_clicked(move || s_add_row.add_row(&sid_add_row)),
        Button::new("+ Cột")
            .variant(ButtonVariant::Ghost)
            .font_size(12.0)
            .on_clicked(move || s_add_col.add_column(&sid_add_col, &next_col_label)),
        Button::new("- Dòng")
            .variant(ButtonVariant::Ghost)
            .font_size(12.0)
            .on_clicked(move || s_del_row.delete_last_row(&sid_del_row)),
        Button::new("- Cột")
            .variant(ButtonVariant::Ghost)
            .font_size(12.0)
            .on_clicked(move || s_del_col.delete_selected_or_last_column(&sid_del_col)),
        Button::new("Chép Excel")
            .variant(ButtonVariant::Outline)
            .font_size(12.0)
            .on_clicked_cx(move |cx, _| {
                if let Some(tsv) = s_copy.extract_sheet_tsv(&sid_copy, true) {
                    cx.platform().set_clipboard_text(&tsv);
                    s_copy.show_toast(
                        format!("Đã sao chép `{sid_copy}` (TSV giữ công thức) vào Clipboard."),
                        false,
                    );
                }
            }),
        Button::new("Mã bảng")
            .variant(ButtonVariant::Ghost)
            .font_size(12.0)
            .on_clicked(move || {
                s_edit.start_block_edit(
                    block_index,
                    format!("Bảng {sid_edit}"),
                    raw_source.clone(),
                );
            }),
    ]
    .gap(4.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    let col_count = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
        .max(1);

    let mut grid = Grid::new().gap(2.0).width(Length::Fill);
    grid = grid.cell(
        0,
        0,
        Text::new("#")
            .font_size(11.0)
            .font_weight(FontWeight::SemiBold),
    );
    for col in 0..col_count {
        grid = grid.cell(
            0,
            col + 1,
            FlexBox::row()
                .width(Length::Fill)
                .hug()
                .justify(Justify::Center)
                .child(
                    Text::new(col_to_letters(col))
                        .font_size(11.0)
                        .font_weight(FontWeight::SemiBold),
                ),
        );
    }

    grid = grid.cell(
        1,
        0,
        Text::new("1")
            .font_size(11.5)
            .font_weight(FontWeight::SemiBold),
    );
    for (col, h_text) in headers.iter().enumerate() {
        grid = grid.cell(
            1,
            col + 1,
            tabular_cell(
                &state,
                block_index,
                sheet_id.clone(),
                1,
                col,
                h_text.clone(),
                h_text.clone(),
                true,
                false,
                false,
            ),
        );
    }

    for (r_idx, row) in rows.iter().enumerate() {
        let row_1based = r_idx + 2;
        grid = grid.cell(
            row_1based,
            0,
            Text::new(row_1based.to_string()).font_size(11.5),
        );
        for cell in row {
            let base = if !cell.formatted.is_empty() {
                cell.formatted.clone()
            } else if !cell.raw.is_empty() {
                cell.raw.clone()
            } else {
                "·".to_owned()
            };
            let suffix = if cell.is_error {
                " ⚠"
            } else if cell.is_formula {
                " ƒ"
            } else {
                ""
            };
            let display = format!("{base}{suffix}");
            grid = grid.cell(
                row_1based,
                cell.col + 1,
                tabular_cell(
                    &state,
                    block_index,
                    sheet_id.clone(),
                    cell.row,
                    cell.col,
                    cell.raw.clone(),
                    display,
                    false,
                    cell.is_numeric,
                    cell.is_error,
                ),
            );
        }
    }

    let card_bg = state
        .appearance
        .zip(&state.system_palette)
        .map(|(p, s)| Paint::Solid(p.card_surface(*s)));
    let card_border = state
        .doc_selected_block
        .zip(&state.appearance)
        .zip(&state.system_palette)
        .map(move |((sel, p), s)| {
            if *sel == Some(block_index) {
                p.accent_color(*s)
            } else {
                p.subtle_border(*s)
            }
        });

    let content = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(8.0)
        .child(bar)
        .child(Divider::horizontal())
        .child(ScrollArea::new(grid).horizontal());

    let menu = block_context_menu(&state, block_index, format!("Bảng {sheet_id}"), raw_menu);
    FlexBox::column()
        .width(Length::Fill)
        .hug()
        .child(ContextMenuArea::new(
            Decoration::new(content)
                .background(card_bg)
                .border_color(card_border)
                .border_width(1.2)
                .border_radius(8.0)
                .padding(12.0),
            menu,
        ))
}

fn visual_content(
    id: &str,
    kind: &str,
    title: Option<String>,
    bitmap: Option<Bitmap>,
    width: f32,
    height: f32,
    error: Option<String>,
) -> FlexBox {
    let caption = match title {
        Some(t) => format!("{t}  ({kind} · {id})"),
        None => format!("{kind} · {id}"),
    };
    let mut inner = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(6.0)
        .align_items(AlignItems::Center);

    if let Some(err) = error {
        inner = inner.child(Text::new(format!("Lỗi dựng hình: {err}")).wrap(TextWrap::WordWrap));
    } else if bitmap.is_some() {
        let disp_h = if kind.starts_with("math:") {
            height.clamp(42.0, 160.0)
        } else {
            height.clamp(190.0, 360.0)
        };
        let disp_w = width.clamp(140.0, 680.0);
        inner = inner.child(
            Image::new(bitmap)
                .fit(Fit::Contain)
                .width(disp_w)
                .height(disp_h),
        );
    }

    inner.child(Text::new(caption).font_size(12.0))
}

fn frontmatter_bibliography_card(state: &UiState) -> impl IntoNode {
    When::new(
        state.doc_frontmatter_bib.map(|m| !m.is_empty()),
        Card::new(
            FlexBox::column()
                .width(Length::Fill)
                .hug()
                .gap(5.0)
                .child(
                    Text::new("📚 Tài liệu tham khảo")
                        .font_size(15.5)
                        .font_weight(FontWeight::SemiBold),
                )
                .child(Divider::horizontal())
                .repeat(&state.doc_frontmatter_bib, |entry: Signal<String>, _| {
                    Text::new(entry).font_size(12.5).wrap(TextWrap::WordWrap)
                }),
        )
        .padding(12.0),
    )
}
