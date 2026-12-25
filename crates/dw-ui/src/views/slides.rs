//! 16:9 Slide projector view with slide thumbnails/list, live canvas, and speaker notes.

use lipos::prelude::*;
use lipos::widgets::{
    Button, Card, FlexBox, Fit, Image, ScrollArea, Splitter, Text, When,
};

use crate::state::{UiSlideItem, UiState};
use crate::templates::InsertBlockKind;

pub fn view(state: &UiState) -> impl IntoNode {
    let s_list = state.clone();
    let s_add_slide = state.clone();

    let sidebar_items = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(6.0)
        .padding(8.0)
        .child(
            lipos::row![
                Text::new("Danh sách Slide").font_weight(FontWeight::SemiBold),
                Button::new("+ Slide").on_clicked(move || s_add_slide.insert_block(InsertBlockKind::Slide)),
            ]
            .gap(6.0)
            .align_items(AlignItems::Center),
        )
        .repeat(&state.doc_slides, move |item: Signal<UiSlideItem>, _| {
            let st = s_list.clone();
            let it = item.clone();
            let active = st.doc_active_slide.clone();
            let label = item.zip(&active).map(|(s, cur)| {
                let marker = if s.index == *cur { "▶ " } else { "" };
                format!("{}{}. {}", marker, s.index + 1, s.title)
            });
            Button::new(label).on_clicked(move || {
                st.doc_active_slide.set(it.get().index);
            })
        });

    let sidebar = Card::new(ScrollArea::new(sidebar_items)).padding(4.0);

    let active_bmp = state
        .doc_slides
        .zip(&state.doc_active_slide)
        .map(|(slides, idx)| slides.get(*idx).and_then(|s| s.bitmap.clone()));
    let has_slides = state.doc_slides.map(|m| !m.is_empty());

    let counter = state
        .doc_slides
        .zip(&state.doc_active_slide)
        .map(|(slides, idx)| {
            if slides.is_empty() {
                "0 / 0".to_owned()
            } else {
                format!("Slide {} / {}", idx + 1, slides.len())
            }
        });

    let notes_text = state
        .doc_slides
        .zip(&state.doc_active_slide)
        .map(|(slides, idx)| {
            slides
                .get(*idx)
                .and_then(|s| s.notes.clone())
                .unwrap_or_else(|| "(Slide này chưa có ghi chú diễn giả)".to_owned())
        });

    let s_prev = state.clone();
    let s_next = state.clone();
    let s_notes = state.clone();

    let stage_box = FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(12.0)
        .gap(8.0)
        .align_items(AlignItems::Center)
        .child(When::new(
            has_slides.clone(),
            Image::new(active_bmp)
                .fit(Fit::Contain)
                .width(780.0)
                .height(438.0),
        ))
        .child(When::new(
            has_slides.map(|b| !*b),
            Card::new(
                Text::new(
                    "Chưa có slide nào. Bấm “+ Slide” hoặc gắn `{.slide}` vào tiêu đề.",
                )
                .wrap(TextWrap::WordWrap),
            )
            .padding(16.0),
        ))
        .child(
            lipos::row![
                Button::new("← Trước").on_clicked(move || s_prev.step_slide(-1)),
                Text::new(counter).font_weight(FontWeight::SemiBold),
                Button::new("Sau →").on_clicked(move || s_next.step_slide(1)),
                Button::new(state.doc_show_notes.map(|on| {
                    if *on {
                        "Ẩn ghi chú"
                    } else {
                        "Ghi chú diễn giả"
                    }
                    .to_owned()
                }))
                .on_clicked(move || s_notes.doc_show_notes.update(|v| *v = !*v)),
            ]
            .gap(10.0)
            .align_items(AlignItems::Center),
        )
        .child(When::new(
            &state.doc_show_notes,
            FlexBox::column()
                .width(Length::Fill)
                .height(Length::Fixed(104.0))
                .flex_child(
                    Card::new(ScrollArea::new(
                        Text::new(notes_text).font_size(13.0).wrap(TextWrap::WordWrap),
                    ))
                    .padding(8.0),
                    1.0,
                ),
        ));

    let splitter = Splitter::new(sidebar, stage_box)
        .ratio(0.22)
        .minimum(180.0, 460.0);

    FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .item(FlexItem::grow(splitter, 1.0))
}
