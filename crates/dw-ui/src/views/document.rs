//! Editorial centered `.demen` page canvas: rich `Markdown` prose, clutter-free
//! `TouchArea` block selection & double-click inline editing, aligned `Grid` sheets with
//! Excel `fx` Enter-advance & 1-click column formatting, plus Split and Source modes.

use dw_doc::calc::col_to_letters;
use lipos::prelude::*;
use lipos::widgets::{
    Button, Card, Decoration, Divider, FlexBox, Fit, Grid, Image, Justify, Markdown, ScrollArea,
    Splitter, Text, TextEdit, TouchArea, When,
};

use crate::state::{DocViewMode, UiDocBlock, UiState};
use crate::templates::InsertBlockKind;

pub fn doc_pane(state: &UiState) -> impl IntoNode {
    let formula_bar = formula_bar_view(state);
    let block_editor = inline_block_editor_view(state);
    let selection_bar = selected_block_bar_view(state);

    let s_blocks = state.clone();
    let block_list = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(12.0)
        .repeat(&state.doc_blocks, move |block: Signal<UiDocBlock>, _| {
            doc_block_item(s_blocks.clone(), block)
        })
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

    let sheet_scroll = ScrollArea::new(
        FlexBox::row()
            .width(Length::Fill)
            .hug()
            .justify(Justify::Center)
            .padding(20.0)
            .item(FlexItem::grow(centered_page, 1.0).max_size(900.0)),
    );

    FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .child(formula_bar)
        .child(block_editor)
        .child(selection_bar)
        .item(FlexItem::grow(sheet_scroll, 1.0))
}

fn formula_bar_view(state: &UiState) -> impl IntoNode {
    let s_submit = state.clone();
    let s_apply = state.clone();
    let s_close = state.clone();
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
                        Text::new("fx").font_weight(FontWeight::Bold),
                        Text::new(state.doc_editing_cell.map(|c| {
                            c.as_ref().map(|x| x.coord_label.clone()).unwrap_or_default()
                        }))
                        .font_size(12.5)
                        .font_weight(FontWeight::SemiBold),
                        TextEdit::new(&state.doc_cell_formula)
                            .focus_handle(&state.formula_focus)
                            .placeholder("Giá trị hoặc công thức (=SUM(B2:B3)) · Enter để lưu & xuống dòng")
                            .width(Length::Fixed(340.0))
                            .on_submitted(move |_| s_submit.apply_cell_edit_and_advance()),
                        Button::new("Áp dụng ↵")
                            .on_clicked(move || s_apply.apply_cell_edit_and_advance()),
                        Button::new("Huỷ")
                            .on_clicked(move || s_close.doc_editing_cell.set(None)),
                    ]
                    .gap(8.0)
                    .wrap(FlexWrap::Wrap)
                    .align_items(AlignItems::Center),
                )
                .child(fmt_buttons),
        )
        .padding(8.0),
    )
}

fn format_pill(label: &'static str, spec: Option<&'static str>, st: UiState) -> impl IntoNode {
    Button::new(label).font_size(12.0).on_clicked(move || {
        if let Some(target) = st.doc_editing_cell.get().clone() {
            st.set_column_format(&target.sheet_id, target.col, spec);
        }
    })
}

fn inline_block_editor_view(state: &UiState) -> impl IntoNode {
    let s_sub = state.clone();
    let s_apply = state.clone();
    let s_close = state.clone();

    When::new(
        state.doc_editing_block.map(|b| b.is_some()),
        Card::new(
            FlexBox::column()
                .width(Length::Fill)
                .hug()
                .gap(6.0)
                .child(
                    Text::new(state.doc_editing_block.map(|b| {
                        let save_hint = if cfg!(target_os = "macos") {
                            "Cmd+Enter để lưu"
                        } else {
                            "Ctrl+Enter để lưu"
                        };
                        b.as_ref()
                            .map(|x| format!("✎ Đang sửa: {}  ({save_hint})", x.label))
                            .unwrap_or_default()
                    }))
                    .font_size(13.0)
                    .font_weight(FontWeight::SemiBold),
                )
                .child(
                    TextEdit::new(&state.doc_block_draft)
                        .focus_handle(&state.block_editor_focus)
                        .multiline(true)
                        .width(Length::Fill)
                        .height(Length::Fixed(116.0))
                        .on_submitted(move |_| s_sub.apply_block_edit()),
                )
                .child(
                    lipos::row![
                        Button::new("Lưu khối").on_clicked(move || s_apply.apply_block_edit()),
                        Button::new("Huỷ").on_clicked(move || s_close.cancel_block_edit()),
                    ]
                    .gap(8.0),
                ),
        )
        .padding(8.0),
    )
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
                Text::new(state.doc_selected_block.map(|sel| {
                    match sel {
                        Some(idx) => format!("Khối đang chọn #{} (nhấp đúp để sửa nhanh)", idx + 1),
                        None => String::new(),
                    }
                }))
                .font_size(12.5)
                .font_weight(FontWeight::SemiBold),
                Button::new("✎ Sửa")
                    .font_size(12.5)
                    .on_clicked(move || s_edit.edit_selected_block()),
                Button::new("↑ Lên")
                    .font_size(12.5)
                    .on_clicked(move || {
                        if let Some(idx) = *s_up.doc_selected_block.get() {
                            s_up.move_block_by(idx, -1);
                        }
                    }),
                Button::new("↓ Xuống")
                    .font_size(12.5)
                    .on_clicked(move || {
                        if let Some(idx) = *s_dn.doc_selected_block.get() {
                            s_dn.move_block_by(idx, 1);
                        }
                    }),
                Button::new("× Xóa khối")
                    .font_size(12.5)
                    .on_clicked(move || {
                        if let Some(idx) = *s_del.doc_selected_block.get() {
                            s_del.delete_block_at(idx);
                        }
                    }),
                Button::new("Bỏ chọn")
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
    .gap(6.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    for kind in quick {
        let st = state.clone();
        row = row.child(
            Button::new(kind.label())
                .font_size(12.0)
                .on_clicked(move || st.insert_block(kind)),
        );
    }
    row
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
    let lbl = edit_label;
    let raw = raw_source;

    FlexBox::column().width(Length::Fill).hug().child(
        TouchArea::new(frame)
            .has_hover(hovered)
            .mouse_cursor(CursorIcon::Pointer)
            .on_tapped(move || s_tap.select_block(Some(block_index)))
            .on_double_tapped(move || {
                s_dbl.start_block_edit(block_index, lbl.clone(), raw.clone());
            }),
    )
}

fn doc_block_item(state: UiState, block: Signal<UiDocBlock>) -> impl IntoNode {
    match block.get().clone() {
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
            FlexBox::column().width(Length::Fill).hug().child(selectable_block(
                &state,
                block_index,
                format!("Tiêu đề H{level}"),
                raw_source,
                content,
            ))
        }
        UiDocBlock::Paragraph {
            block_index,
            raw_source,
            text,
        } => {
            let st_img = state.clone();
            let content = FlexBox::column()
                .width(Length::Fill)
                .hug()
                .child(Markdown::new(text).image_resolver(move |src| {
                    Value::constant(st_img.resolve_asset_bitmap(src))
                }));
            FlexBox::column().width(Length::Fill).hug().child(selectable_block(
                &state,
                block_index,
                "Đoạn văn bản".to_owned(),
                raw_source,
                content,
            ))
        }
        UiDocBlock::Sheet {
            block_index,
            raw_source,
            id,
            title,
            headers,
            rows,
        } => sheet_card(state, block_index, raw_source, id, title, headers, rows),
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
            FlexBox::column().width(Length::Fill).hug().child(selectable_block(
                &state,
                block_index,
                id,
                raw_source,
                content,
            ))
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
                    .child(Text::new(lang.clone()).font_size(11.5).font_weight(FontWeight::SemiBold))
                    .child(Text::new(body).font_size(12.5).wrap(TextWrap::WordWrap)),
            )
            .padding(10.0);
            FlexBox::column().width(Length::Fill).hug().child(selectable_block(
                &state,
                block_index,
                format!("Khối mã {lang}"),
                raw_source,
                content,
            ))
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

            let info_touch = TouchArea::new(
                FlexBox::column()
                    .width(Length::Fill)
                    .hug()
                    .child(
                        Text::new(format!("🎞 Slide #{}: {} ({layout})", slide_index + 1, title))
                            .font_weight(FontWeight::SemiBold)
                            .wrap(TextWrap::WordWrap),
                    ),
            )
            .mouse_cursor(CursorIcon::Pointer)
            .on_tapped({
                let s = state.clone();
                move || s.select_block(Some(block_index))
            })
            .on_double_tapped(move || {
                state.start_block_edit(
                    block_index,
                    format!("Slide #{}", slide_index + 1),
                    raw_source.clone(),
                );
            });

            FlexBox::column().width(Length::Fill).hug().child(
                Decoration::new(
                    FlexBox::row()
                        .width(Length::Fill)
                        .hug()
                        .gap(10.0)
                        .align_items(AlignItems::Center)
                        .item(FlexItem::grow(info_touch, 1.0))
                        .child(Button::new("▶ Trình chiếu").on_clicked(move || {
                            st_play.doc_active_slide.set(slide_index);
                            st_play.doc_view_mode.set(DocViewMode::Slides);
                        })),
                )
                .background(card_bg)
                .border_color(card_border)
                .border_width(1.0)
                .border_radius(8.0)
                .padding(10.0),
            )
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
            FlexBox::column().width(Length::Fill).hug().child(selectable_block(
                &state,
                block_index,
                "Đường phân cách".to_owned(),
                raw_source,
                content,
            ))
        }
    }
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
    let next_col_label = format!("Cột {}", headers.len() + 1);

    let bar = lipos::row![
        Button::new(header_title)
            .font_weight(FontWeight::SemiBold)
            .on_clicked(move || s_sel.select_block(Some(block_index))),
        Button::new("+ Dòng")
            .font_size(12.0)
            .on_clicked(move || s_add_row.add_row(&sid_add_row)),
        Button::new("+ Cột")
            .font_size(12.0)
            .on_clicked(move || s_add_col.add_column(&sid_add_col, &next_col_label)),
        Button::new("- Dòng")
            .font_size(12.0)
            .on_clicked(move || s_del_row.delete_last_row(&sid_del_row)),
        Button::new("- Cột")
            .font_size(12.0)
            .on_clicked(move || s_del_col.delete_selected_or_last_column(&sid_del_col)),
        Button::new("📋 Chép Excel")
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
            .font_size(12.0)
            .on_clicked(move || {
                s_edit.start_block_edit(
                    block_index,
                    format!("Bảng {sid_edit}"),
                    raw_source.clone(),
                );
            }),
    ]
    .gap(5.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    let col_count = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
        .max(1);

    let mut grid = Grid::new().gap(4.0);
    grid = grid.cell(
        0,
        0,
        Text::new("#").font_size(11.0).font_weight(FontWeight::SemiBold),
    );
    for col in 0..col_count {
        grid = grid.cell(
            0,
            col + 1,
            Text::new(col_to_letters(col))
                .font_size(11.0)
                .font_weight(FontWeight::SemiBold),
        );
    }

    grid = grid.cell(
        1,
        0,
        Text::new("1").font_size(11.5).font_weight(FontWeight::SemiBold),
    );
    for (col, h_text) in headers.iter().enumerate() {
        let st = state.clone();
        let sid = sheet_id.clone();
        let raw_hdr = h_text.clone();
        let active_edit = st.doc_editing_cell.clone();
        let label = active_edit.map(move |sel| {
            let prefix = match sel {
                Some(s) if s.sheet_id == sid && s.row == 1 && s.col == col => "▸ ",
                _ => "",
            };
            format!("{prefix}{raw_hdr}")
        });
        let sid_click = sheet_id.clone();
        let raw_click = h_text.clone();
        grid = grid.cell(
            1,
            col + 1,
            Button::new(label)
                .font_size(13.0)
                .font_weight(FontWeight::SemiBold)
                .on_clicked(move || {
                    st.select_block(Some(block_index));
                    st.select_cell(sid_click.clone(), 1, col, raw_click.clone());
                }),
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
            let st = state.clone();
            let sid = sheet_id.clone();
            let sid_click = sheet_id.clone();
            let raw_click = cell.raw.clone();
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
            let c_row = cell.row;
            let c_col = cell.col;
            let label = st.doc_editing_cell.map(move |sel| {
                let prefix = match sel {
                    Some(s) if s.sheet_id == sid && s.row == c_row && s.col == c_col => "▸ ",
                    _ => "",
                };
                format!("{prefix}{base}{suffix}")
            });
            grid = grid.cell(
                row_1based,
                cell.col + 1,
                Button::new(label).font_size(13.0).on_clicked(move || {
                    st.select_block(Some(block_index));
                    st.select_cell(sid_click.clone(), c_row, c_col, raw_click.clone());
                }),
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

    FlexBox::column().width(Length::Fill).hug().child(
        Decoration::new(content)
            .background(card_bg)
            .border_color(card_border)
            .border_width(1.2)
            .border_radius(8.0)
            .padding(12.0),
    )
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
