//! Quiet outline navigation sidebar harmonizing with Lipos CELLOS and PAPER designs,
//! jumping and scrolling smoothly to the clicked block.

use lipos::prelude::*;
use lipos::widgets::{
    Badge, BadgeKind, Button, ButtonVariant, Card, Divider, FlexBox, ScrollArea, Text,
};

use crate::document_engine::OutlineItem;
use crate::state::UiState;

pub fn view(state: &UiState) -> impl IntoNode {
    let s_item = state.clone();
    let list = FlexBox::column().width(Length::Fill).hug().gap(2.0).repeat(
        &state.doc_outline,
        move |item: Signal<OutlineItem>, _| {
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
            Button::new(label)
                .variant(ButtonVariant::Ghost)
                .font_size(12.5)
                .on_clicked(move || {
                    let cur = it.get().clone();
                    st.select_outline_item(&cur);
                })
        },
    );

    let count_badge = state.doc_outline.map(|m| format!("{}", m.len()));

    Card::new(
        FlexBox::column()
            .width(Length::Fill)
            .height(Length::Fill)
            .gap(6.0)
            .child(
                lipos::row![
                    Text::new("Mục lục")
                        .font_size(13.5)
                        .font_weight(FontWeight::SemiBold),
                    Badge::new(count_badge).kind(BadgeKind::Neutral),
                ]
                .gap(6.0)
                .align_items(AlignItems::Center),
            )
            .child(Text::new(&state.doc_stats_line).font_size(11.5))
            .child(Divider::horizontal())
            .item(FlexItem::grow(ScrollArea::new(list), 1.0)),
    )
    .padding(8.0)
}
