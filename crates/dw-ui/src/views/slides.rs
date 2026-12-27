//! 16:9 Slide projector view, cinema fullscreen stage, and keyboard shortcut navigation.

use lipos::WindowState;
use lipos::prelude::*;
use lipos::shortcuts::KeyCombo;
use lipos::widgets::{
    Button, ButtonVariant, Card, Decoration, Fit, FlexBox, Image, LineIcon, ScrollArea,
    ShortcutArea, Splitter, Text, TouchArea, When,
};

use crate::state::{UiSlideItem, UiState};
use crate::templates::InsertBlockKind;

fn bind_slide_shortcuts(state: &UiState, bind_escape: bool, child: impl IntoNode) -> ShortcutArea {
    let mut area = ShortcutArea::new(child);

    for combo_str in ["Right", "Down", "PageDown", "Space", "Enter"] {
        if let Some(combo) = KeyCombo::parse(combo_str) {
            let st = state.clone();
            area = area.shortcut(combo, move || st.step_slide(1));
        }
    }
    for combo_str in ["Left", "Up", "PageUp", "Backspace"] {
        if let Some(combo) = KeyCombo::parse(combo_str) {
            let st = state.clone();
            area = area.shortcut(combo, move || st.step_slide(-1));
        }
    }
    if let Some(combo) = KeyCombo::parse("Home") {
        let st = state.clone();
        area = area.shortcut(combo, move || st.go_to_slide(0));
    }
    if let Some(combo) = KeyCombo::parse("End") {
        let st = state.clone();
        area = area.shortcut(combo, move || st.go_to_last_slide());
    }
    if let Some(combo) = KeyCombo::parse("n") {
        let st = state.clone();
        area = area.shortcut(combo, move || st.doc_show_notes.update(|v| *v = !*v));
    }
    for combo_str in ["f", "F11"] {
        if let Some(combo) = KeyCombo::parse(combo_str) {
            let st = state.clone();
            area = area.shortcut(combo, move || st.toggle_slide_fullscreen());
        }
    }
    if bind_escape && let Some(combo) = KeyCombo::parse("Escape") {
        let st = state.clone();
        area = area.shortcut(combo, move || st.handle_slide_escape());
    }

    area
}

/// Normal embedded Slides projector mode with slide sidebar, stage preview, and notes.
pub fn view(state: &UiState) -> impl IntoNode {
    let s_list = state.clone();
    let s_add_slide = state.clone();
    let s_add_img = state.clone();

    let sidebar_items = FlexBox::column()
        .width(Length::Fill)
        .hug()
        .gap(6.0)
        .padding(8.0)
        .child(
            lipos::row![
                Text::new("Danh sách Slide").font_weight(FontWeight::SemiBold),
                Button::new("+ Slide")
                    .variant(ButtonVariant::Outline)
                    .font_size(12.0)
                    .on_clicked(move || s_add_slide.insert_block(InsertBlockKind::Slide)),
                Button::new("+ Ảnh")
                    .icon(LineIcon::Image)
                    .variant(ButtonVariant::Ghost)
                    .font_size(12.0)
                    .on_clicked(move || s_add_img.pick_insert_image()),
            ]
            .gap(6.0)
            .wrap(FlexWrap::Wrap)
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
            Button::new(label)
                .variant(ButtonVariant::Ghost)
                .on_clicked(move || {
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
    let s_full = state.clone();
    let s_tap_next = state.clone();
    let s_tap_prev = state.clone();

    let stage_touch = TouchArea::new(
        Image::new(active_bmp)
            .fit(Fit::Contain)
            .width(820.0)
            .height(461.0),
    )
    .mouse_cursor(CursorIcon::Pointer)
    .on_tapped(move || s_tap_next.step_slide(1))
    .on_secondary_tapped(move |_| s_tap_prev.step_slide(-1));

    let stage_box = FlexBox::column()
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(12.0)
        .gap(8.0)
        .align_items(AlignItems::Center)
        .child(When::new(has_slides.clone(), stage_touch))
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
                        "Ẩn ghi chú (N)"
                    } else {
                        "Ghi chú (N)"
                    }
                    .to_owned()
                }))
                .on_clicked(move || s_notes.doc_show_notes.update(|v| *v = !*v)),
                Button::new("⛶ Toàn màn hình (F11)")
                    .variant(ButtonVariant::Primary)
                    .on_clicked_cx(move |cx, _| {
                        cx.platform().set_window_state(WindowState::Maximized);
                        s_full.enter_slide_fullscreen();
                    }),
            ]
            .gap(8.0)
            .wrap(FlexWrap::Wrap)
            .align_items(AlignItems::Center),
        )
        .child(
            Text::new("Phím tắt: ←/→ hoặc Space chuyển slide · Home/End · N ghi chú · F11 toàn màn hình · Esc thoát")
                .font_size(11.5),
        )
        .child(When::new(
            &state.doc_show_notes,
            FlexBox::column()
                .width(Length::Fill)
                .height(Length::Fixed(96.0))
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

    bind_slide_shortcuts(
        state,
        false,
        FlexBox::column()
            .width(Length::Fill)
            .height(Length::Fill)
            .item(FlexItem::grow(splitter, 1.0)),
    )
}

/// Distraction-free 16:9 cinema fullscreen presentation view (`F5` / `F11`).
pub fn fullscreen_view(state: &UiState) -> impl IntoNode {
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
                .unwrap_or_else(|| "(Không có ghi chú diễn giả)".to_owned())
        });

    let s_prev = state.clone();
    let s_next = state.clone();
    let s_notes = state.clone();
    let s_exit = state.clone();
    let s_tap_next = state.clone();
    let s_tap_prev = state.clone();

    let canvas_area = TouchArea::new(
        FlexBox::column()
            .width(Length::Fill)
            .height(Length::Fill)
            .align_items(AlignItems::Center)
            .flex_child(
                When::new(
                    has_slides.clone(),
                    Image::new(active_bmp)
                        .fit(Fit::Contain)
                        .width(1536.0)
                        .height(864.0),
                ),
                1.0,
            )
            .child(When::new(
                has_slides.map(|b| !*b),
                Card::new(Text::new(
                    "Tài liệu chưa có slide nào. Nhấn Esc để quay lại biên tập.",
                ))
                .padding(18.0),
            )),
    )
    .mouse_cursor(CursorIcon::Pointer)
    .on_tapped(move || s_tap_next.step_slide(1))
    .on_secondary_tapped(move |_| s_tap_prev.step_slide(-1));

    let notes_strip = When::new(
        &state.doc_show_notes,
        FlexBox::column()
            .width(Length::Fill)
            .height(Length::Fixed(78.0))
            .flex_child(
                Card::new(ScrollArea::new(
                    Text::new(notes_text)
                        .font_size(13.0)
                        .wrap(TextWrap::WordWrap),
                ))
                .padding(8.0),
                1.0,
            ),
    );

    let controls = Card::new(
        lipos::row![
            Button::new("← Trước (←)").on_clicked(move || s_prev.step_slide(-1)),
            Text::new(counter).font_weight(FontWeight::SemiBold),
            Button::new("Sau → (Space)").on_clicked(move || s_next.step_slide(1)),
            Button::new(state.doc_show_notes.map(|on| {
                if *on {
                    "Ẩn ghi chú (N)"
                } else {
                    "Ghi chú (N)"
                }
                .to_owned()
            }))
            .on_clicked(move || s_notes.doc_show_notes.update(|v| *v = !*v)),
            Button::new("✕ Thoát trình chiếu (Esc)")
                .variant(ButtonVariant::Danger)
                .on_clicked_cx(move |cx, _| {
                    cx.platform().set_window_state(WindowState::Restored);
                    s_exit.exit_slide_fullscreen();
                }),
        ]
        .gap(10.0)
        .wrap(FlexWrap::Wrap)
        .align_items(AlignItems::Center),
    )
    .padding(6.0);

    let stage = Decoration::new(
        FlexBox::column()
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(14.0)
            .gap(10.0)
            .align_items(AlignItems::Center)
            .item(FlexItem::grow(canvas_area, 1.0))
            .child(notes_strip)
            .child(controls),
    )
    .background(Color::rgb(0x0B, 0x0C, 0x0E));

    bind_slide_shortcuts(state, true, stage)
}
