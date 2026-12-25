//! Interactive Outline sidebar listing headings, spreadsheets, visuals, math, and slides.

use lipos::prelude::*;
use lipos::widgets::{Button, Card, Divider, FlexBox, ScrollArea, Text};

use crate::document_engine::OutlineItem;
use crate::state::{DocViewMode, UiState};

pub fn view(state: &UiState) -> impl IntoNode {
    let s_item = state.clone();
    let list = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(4.0)
        .repeat(&state.doc_outline, move |item: Signal<OutlineItem>, _| {
            let st = s_item.clone();
            let it = item.clone();
            let selected = st.doc_selected_block.clone();
            let label = item.zip(&selected).map(|(o, sel)| {
                let mark = if *sel == Some(o.block_index) {
                    "▸ "
                } else {
                    ""
                };
                format!("{mark}{} {}", o.kind_icon, o.label)
            });
            Button::new(label).on_clicked(move || {
                let cur = it.get().clone();
                st.select_outline_item(&cur);
                if cur.slide_index.is_some() && *st.doc_view_mode.get() == DocViewMode::Slides {
                    // already synced slide index
                }
            })
        });

    Card::new(
        FlexBox::column()
            .width(Length::Fill)
            .height(Length::Fill)
            .gap(6.0)
            .child(
                Text::new("Mục lục tài liệu")
                    .font_size(14.0)
                    .font_weight(FontWeight::SemiBold),
            )
            .child(Text::new(&state.doc_stats_line).font_size(11.5))
            .child(Divider::horizontal())
            .item(FlexItem::grow(ScrollArea::new(list), 1.0)),
    )
    .padding(8.0)
}
