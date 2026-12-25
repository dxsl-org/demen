//! Document-first living `.demen` editor, interactive Lipos `Grid` spreadsheets,
//! contextual `fx` formula bar, inline block editor, Split view, and Source view.

use dw_doc::calc::col_to_letters;
use lipos::prelude::*;
use lipos::widgets::{
    Button, Card, Divider, FlexBox, Fit, Grid, Image, ScrollArea, Splitter, Text, TextEdit, When,
};

use crate::state::{DocViewMode, UiDocBlock, UiState};
use crate::templates::InsertBlockKind;

pub fn doc_pane(state: &UiState) -> impl IntoNode {
    let s_apply_cell = state.clone();
    let s_close_cell = state.clone();
    let s_apply_blk = state.clone();
    let s_close_blk = state.clone();

    let formula_bar = When::new(
        state.doc_editing_cell.map(|c| c.is_some()),
        Card::new(
            lipos::row![
                Text::new("fx").font_weight(FontWeight::Bold),
                Text::new(state.doc_editing_cell.map(|c| {
                    c.as_ref().map(|x| x.coord_label.clone()).unwrap_or_default()
                }))
                .font_weight(FontWeight::SemiBold),
                TextEdit::new(&state.doc_cell_formula)
                    .placeholder("Giá trị hoặc công thức (=SUM(B2:B3))")
                    .width(Length::Fixed(320.0)),
                Button::new("Áp dụng").on_clicked(move || s_apply_cell.apply_cell_edit()),
                Button::new("Huỷ").on_clicked(move || s_close_cell.doc_editing_cell.set(None)),
            ]
            .gap(8.0)
            .wrap(FlexWrap::Wrap)
            .align_items(AlignItems::Center),
        )
        .padding(8.0),
    );

    let block_editor = When::new(
        state.doc_editing_block.map(|b| b.is_some()),
        Card::new(
            FlexBox::column()
                .width(Length::Fill)
                .hug()
                .gap(6.0)
                .child(
                    Text::new(state.doc_editing_block.map(|b| {
                        b.as_ref()
                            .map(|x| format!("Sửa khối: {}", x.label))
                            .unwrap_or_default()
                    }))
                    .font_weight(FontWeight::SemiBold),
                )
                .child(
                    TextEdit::new(&state.doc_block_draft)
                        .multiline(true)
                        .width(Length::Fill)
                        .height(Length::Fixed(110.0)),
                )
                .child(
                    lipos::row![
                        Button::new("Lưu khối").on_clicked(move || s_apply_blk.apply_block_edit()),
                        Button::new("Huỷ").on_clicked(move || s_close_blk.cancel_block_edit()),
                    ]
                    .gap(8.0),
                ),
        )
        .padding(8.0),
    );

    let s_blocks = state.clone();
    let block_list = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(10.0)
        .padding(14.0)
        .repeat(&state.doc_blocks, move |block: Signal<UiDocBlock>, _| {
            doc_block_card(s_blocks.clone(), block)
        })
        .child(Divider::horizontal())
        .child(quick_append_strip(state));

    FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .child(formula_bar)
        .child(block_editor)
        .item(FlexItem::grow(ScrollArea::new(block_list), 1.0))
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
        .minimum(260.0, 340.0);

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
        Text::new("Thêm tiếp vào cuối tài liệu:")
            .font_size(12.5)
            .font_weight(FontWeight::SemiBold),
    ]
    .gap(6.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    for kind in quick {
        let st = state.clone();
        row = row.child(Button::new(kind.label()).on_clicked(move || st.insert_block(kind)));
    }
    row
}

fn block_actions_row(
    state: UiState,
    block_index: usize,
    edit_label: String,
    raw_source: String,
) -> impl IntoNode {
    let s_edit = state.clone();
    let s_up = state.clone();
    let s_dn = state.clone();
    let s_del = state;

    lipos::row![
        Button::new("Sửa").on_clicked(move || {
            s_edit.start_block_edit(block_index, edit_label.clone(), raw_source.clone());
        }),
        Button::new("↑").on_clicked(move || s_up.move_block_by(block_index, -1)),
        Button::new("↓").on_clicked(move || s_dn.move_block_by(block_index, 1)),
        Button::new("×").on_clicked(move || s_del.delete_block_at(block_index)),
    ]
    .gap(4.0)
    .align_items(AlignItems::Center)
}

fn doc_block_card(state: UiState, block: Signal<UiDocBlock>) -> impl IntoNode {
    match block.get().clone() {
        UiDocBlock::Heading {
            block_index,
            raw_source,
            level,
            text,
            slide_marker,
        } => {
            let size = match level {
                1 => 24.0,
                2 => 19.5,
                3 => 16.5,
                _ => 15.0,
            };
            let label = if slide_marker {
                format!("{text}  [Slide]")
            } else {
                text
            };
            FlexBox::column()
                .width(Length::Fill)
                .hug()
                .gap(4.0)
                .child(
                    lipos::row![
                        Text::new(label)
                            .font_size(size)
                            .font_weight(FontWeight::SemiBold)
                            .wrap(TextWrap::WordWrap),
                        block_actions_row(
                            state,
                            block_index,
                            format!("Tiêu đề H{level}"),
                            raw_source,
                        ),
                    ]
                    .gap(8.0)
                    .wrap(FlexWrap::Wrap)
                    .align_items(AlignItems::Center),
                )
        }
        UiDocBlock::Paragraph {
            block_index,
            raw_source,
            text,
        } => FlexBox::column().width(Length::Fill).hug().child(
            Card::new(
                FlexBox::column()
                    .width(Length::Fill)
                    .hug()
                    .gap(6.0)
                    .child(Text::new(text).font_size(14.5).wrap(TextWrap::WordWrap))
                    .child(block_actions_row(
                        state,
                        block_index,
                        "Đoạn văn bản".to_owned(),
                        raw_source,
                    )),
            )
            .padding(10.0),
        ),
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
        } => visual_card(
            state,
            block_index,
            raw_source,
            id,
            kind,
            title,
            bitmap,
            width,
            height,
            error,
        ),
        UiDocBlock::Code {
            block_index,
            raw_source,
            lang,
            body,
        } => FlexBox::column().width(Length::Fill).hug().child(
            Card::new(
                FlexBox::column()
                    .width(Length::Fill)
                    .hug()
                    .gap(6.0)
                    .child(
                        lipos::row![
                            Text::new(lang).font_size(11.5).font_weight(FontWeight::SemiBold),
                            block_actions_row(
                                state,
                                block_index,
                                "Khối mã".to_owned(),
                                raw_source,
                            ),
                        ]
                        .gap(8.0)
                        .align_items(AlignItems::Center),
                    )
                    .child(Text::new(body).font_size(12.5).wrap(TextWrap::WordWrap)),
            )
            .padding(8.0),
        ),
        UiDocBlock::SlideRef {
            block_index,
            raw_source,
            slide_index,
            title,
            layout,
        } => {
            let st_play = state.clone();
            FlexBox::column().width(Length::Fill).hug().child(
                Card::new(
                    lipos::row![
                        Text::new(format!("🎞 Slide #{}: {} ({layout})", slide_index + 1, title))
                            .font_weight(FontWeight::SemiBold)
                            .wrap(TextWrap::WordWrap),
                        Button::new("▶ Trình chiếu").on_clicked(move || {
                            st_play.doc_active_slide.set(slide_index);
                            st_play.doc_view_mode.set(DocViewMode::Slides);
                        }),
                        block_actions_row(
                            state,
                            block_index,
                            format!("Slide #{}", slide_index + 1),
                            raw_source,
                        ),
                    ]
                    .gap(8.0)
                    .wrap(FlexWrap::Wrap)
                    .align_items(AlignItems::Center),
                )
                .padding(8.0),
            )
        }
        UiDocBlock::ThematicBreak {
            block_index,
            raw_source,
        } => FlexBox::column()
            .width(Length::Fill)
            .hug()
            .gap(4.0)
            .child(Divider::horizontal())
            .child(block_actions_row(
                state,
                block_index,
                "Đường phân cách".to_owned(),
                raw_source,
            )),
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

    let s_add_row = state.clone();
    let s_add_col = state.clone();
    let s_del_row = state.clone();
    let s_tsv = state.clone();
    let sid_add_row = sheet_id.clone();
    let sid_add_col = sheet_id.clone();
    let sid_del_row = sheet_id.clone();
    let sid_tsv = sheet_id.clone();
    let next_col_label = format!("Cột {}", headers.len() + 1);

    let bar = lipos::row![
        Text::new(header_title).font_weight(FontWeight::SemiBold),
        Button::new("+ Dòng").on_clicked(move || s_add_row.add_row(&sid_add_row)),
        Button::new("+ Cột").on_clicked(move || s_add_col.add_column(&sid_add_col, &next_col_label)),
        Button::new("- Dòng").on_clicked(move || s_del_row.delete_last_row(&sid_del_row)),
        Button::new("Chép TSV").on_clicked(move || s_tsv.copy_sheet_tsv(sid_tsv.clone(), true)),
        block_actions_row(
            state.clone(),
            block_index,
            format!("Bảng {sheet_id}"),
            raw_source,
        ),
    ]
    .gap(6.0)
    .wrap(FlexWrap::Wrap)
    .align_items(AlignItems::Center);

    let col_count = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
        .max(1);

    let mut grid = Grid::new().gap(4.0);
    // Row 0: Excel-style column letters (#, A, B, C...)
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

    // Row 1: Editable table headers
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
                .font_weight(FontWeight::SemiBold)
                .on_clicked(move || st.select_cell(sid_click.clone(), 1, col, raw_click.clone())),
        );
    }

    // Rows 2..N: Data & formula cells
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
                Button::new(label).on_clicked(move || {
                    st.select_cell(sid_click.clone(), c_row, c_col, raw_click.clone());
                }),
            );
        }
    }

    let content = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(8.0)
        .child(bar)
        .child(Divider::horizontal())
        .child(ScrollArea::new(grid).horizontal());

    FlexBox::column()
        .width(Length::Fill)
        .hug()
        .child(Card::new(content).padding(10.0))
}

#[allow(clippy::too_many_arguments)]
fn visual_card(
    state: UiState,
    block_index: usize,
    raw_source: String,
    id: String,
    kind: String,
    title: Option<String>,
    bitmap: Option<Bitmap>,
    width: f32,
    height: f32,
    error: Option<String>,
) -> FlexBox {
    let header = match title {
        Some(t) => format!("{t}  ({kind} · {id})"),
        None => format!("{kind} · {id}"),
    };
    let mut inner = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(6.0)
        .child(
            lipos::row![
                Text::new(header)
                    .font_size(13.0)
                    .font_weight(FontWeight::SemiBold),
                block_actions_row(state, block_index, id, raw_source),
            ]
            .gap(8.0)
            .wrap(FlexWrap::Wrap)
            .align_items(AlignItems::Center),
        );

    if let Some(err) = error {
        inner = inner.child(Text::new(format!("Lỗi dựng hình: {err}")).wrap(TextWrap::WordWrap));
    } else if bitmap.is_some() {
        let disp_h = if kind.starts_with("math:") {
            height.clamp(42.0, 160.0)
        } else {
            height.clamp(180.0, 340.0)
        };
        let disp_w = width.clamp(120.0, 640.0);
        inner = inner.child(
            Image::new(bitmap)
                .fit(Fit::Contain)
                .width(disp_w)
                .height(disp_h),
        );
    }

    FlexBox::column()
        .width(Length::Fill)
        .hug()
        .child(Card::new(inner).padding(10.0))
}
