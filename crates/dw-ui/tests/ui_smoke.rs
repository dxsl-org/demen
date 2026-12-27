//! Headless Lipos `Harness` and integration tests for Demen v0.0.2
//! (Lipos & Paper designs, centered rich Markdown editorial page, `TouchArea` block selection,
//! Excel `fx` Enter-advance & column formatting, Search/Replace, Clipboard interop, and Slides).

use dw_doc::{DemenExportFormat, StorageMode, StoragePolicy};
use dw_ui::recent::{load_recent_from, record_recent_in};
use dw_ui::state::{DocViewMode, UiDocBlock, UiState};
use dw_ui::templates::{DocTemplate, InsertBlockKind};
use dw_ui::theme::AppearancePreset;
use dw_ui::views;
use lipos::testing::Harness;
use lipos::theme::SystemPalette;

fn make_harness(state: &UiState) -> Harness {
    let mut h = Harness::new(views::root_view(state), (1360, 860));
    h.app()
        .follow_design(state.appearance.map(|preset| preset.design()));
    h.app().follow_palette(
        state
            .appearance
            .map(|preset| preset.palette(SystemPalette::Light)),
    );
    h
}

#[test]
fn launches_into_editorial_document_and_switches_cellos_and_paper_designs() {
    let state = UiState::new(None);
    assert_eq!(*state.doc_view_mode.get(), DocViewMode::Document);
    assert_eq!(*state.appearance.get(), AppearancePreset::CellosLight);
    assert!(state.doc_blocks.get().len() >= 5);
    assert!(!state.doc_slides.get().is_empty());
    assert!(state.doc_diagnostics.get().is_empty());

    let mut h = make_harness(&state);
    state.set_appearance(AppearancePreset::CellosLight);
    let cellos_light = h.frame();

    state.set_appearance(AppearancePreset::PaperLight);
    let paper_light = h.frame();

    state.set_appearance(AppearancePreset::PaperDark);
    let paper_dark = h.frame();

    state.set_appearance(AppearancePreset::CellosDark);
    let cellos_dark = h.frame();

    assert_ne!(cellos_light, paper_light);
    assert_ne!(paper_light, paper_dark);
    assert_ne!(cellos_light, cellos_dark);
    assert_ne!(paper_dark, cellos_dark);
}

#[test]
fn multi_tab_lifecycle_preserves_state_and_switches_cleanly() {
    let state = UiState::new(None);
    let mut h = make_harness(&state);
    assert_eq!(state.tabs_model.get().len(), 1);
    let tab1_id = *state.active_tab_id.get();

    state.new_tab_from_template(DocTemplate::FinanceSheet);
    let tab2_id = *state.active_tab_id.get();
    assert_ne!(tab1_id, tab2_id);
    assert_eq!(state.tabs_model.get().len(), 2);
    let _ = h.frame();

    state.new_tab_from_template(DocTemplate::SlideDeck);
    let tab3_id = *state.active_tab_id.get();
    assert_eq!(state.tabs_model.get().len(), 3);
    assert_eq!(*state.doc_view_mode.get(), DocViewMode::Slides);
    let _ = h.frame();

    state.insert_block(InsertBlockKind::Paragraph);
    assert!(*state.doc_dirty.get());

    state.switch_tab(tab1_id);
    assert_eq!(*state.active_tab_id.get(), tab1_id);
    assert!(!*state.doc_dirty.get());
    assert_eq!(state.doc_title.get().as_str(), "Báo cáo Tài chính Quý 3");

    state.switch_tab(tab3_id);
    assert!(*state.doc_dirty.get());

    state.close_tab(tab3_id);
    state.close_tab(tab2_id);
    state.close_tab(tab1_id);
    assert_eq!(state.tabs_model.get().len(), 1);
    let _ = h.frame();
}

#[test]
fn quick_insert_all_block_kinds_produces_valid_demen_and_renders() {
    let state = UiState::new(None);
    state.new_tab_from_template(DocTemplate::Blank);
    let mut h = make_harness(&state);

    for kind in InsertBlockKind::ALL {
        state.insert_block(kind);
    }

    assert!(state.doc_diagnostics.get().is_empty());
    assert!(state.doc_blocks.get().len() >= InsertBlockKind::ALL.len());
    assert!(!state.doc_slides.get().is_empty());

    for mode in DocViewMode::ALL {
        state.doc_view_mode.set(mode);
        let _ = h.frame();
    }
}

#[test]
fn spreadsheet_fx_enter_advance_column_formats_delete_and_undo_redo_work() {
    let state = UiState::new(None);
    let mut h = make_harness(&state);

    // 1. Select C2 and press Enter (`apply_cell_edit_and_advance`) -> updates total and moves to C3
    state.select_cell("tbl:q3".to_owned(), 2, 2, "1200000".to_owned());
    state.doc_cell_formula.set("2000000".to_owned());
    state.apply_cell_edit_and_advance();
    assert!(*state.doc_dirty.get());

    let advanced_row = state
        .doc_editing_cell
        .get()
        .as_ref()
        .map(|c| (c.row, c.col))
        .expect("cursor moved down to next row");
    assert_eq!(advanced_row, (3, 2));

    let total_c4 = {
        let blocks = state.doc_blocks.get();
        (0..blocks.len())
            .filter_map(|i| blocks.get(i))
            .find_map(|b| match b {
                UiDocBlock::Sheet { id, rows, .. } if id == "tbl:q3" => {
                    Some(rows[2][2].formatted.clone())
                }
                _ => None,
            })
            .expect("tbl:q3 present")
    };
    assert_eq!(total_c4, "4.100.000 ₫");
    let _ = h.frame();

    // 2. Column formatting pill (C -> usd, then restore vnd)
    state.set_column_format("tbl:q3", 2, Some("usd"));
    let total_usd = {
        let blocks = state.doc_blocks.get();
        (0..blocks.len())
            .filter_map(|i| blocks.get(i))
            .find_map(|b| match b {
                UiDocBlock::Sheet { id, rows, .. } if id == "tbl:q3" => {
                    Some(rows[2][2].formatted.clone())
                }
                _ => None,
            })
            .expect("tbl:q3 usd")
    };
    assert!(total_usd.starts_with('$'));

    // 3. Add row, add column, delete row, delete column
    state.add_row("tbl:q3");
    state.add_column("tbl:q3", "Ghi chú");
    state.delete_row("tbl:q3", 5);
    state.delete_column("tbl:q3", 4);
    let (hdr_len, row_len) = {
        let blocks = state.doc_blocks.get();
        (0..blocks.len())
            .filter_map(|i| blocks.get(i))
            .find_map(|b| match b {
                UiDocBlock::Sheet {
                    id, headers, rows, ..
                } if id == "tbl:q3" => Some((headers.len(), rows.len())),
                _ => None,
            })
            .expect("tbl:q3 shape")
    };
    assert_eq!(hdr_len, 4);
    assert_eq!(row_len, 3);

    // 4. Undo all the way back cleanly and Redo
    while *state.can_undo.get() {
        state.undo();
    }
    let total_restored = {
        let blocks = state.doc_blocks.get();
        (0..blocks.len())
            .filter_map(|i| blocks.get(i))
            .find_map(|b| match b {
                UiDocBlock::Sheet { id, rows, .. } if id == "tbl:q3" => {
                    Some(rows[2][2].formatted.clone())
                }
                _ => None,
            })
            .expect("tbl:q3 after undo")
    };
    assert_eq!(total_restored, "3.300.000 ₫");

    state.redo();
    assert!(*state.can_redo.get());
    let _ = h.frame();
}

#[test]
fn contextual_block_selection_edit_search_replace_and_outline_work() {
    let state = UiState::new(None);
    let mut h = make_harness(&state);

    // Select block 1 and trigger inline edit via contextual bar / shortcut helper
    state.select_block(Some(1));
    let _ = h.frame();
    state.edit_selected_block();
    assert!(state.doc_editing_block.get().is_some());
    state
        .doc_block_draft
        .set("Nội dung **Markdown** mới với *nghiêng*.".to_owned());
    state.apply_block_edit();
    assert!(state.doc_source.get().contains("**Markdown**"));

    // Search & Replace (with match counting and Replace All + Undo)
    state.open_search_bar();
    state.search_query.set("Quý 3".to_owned());
    state.update_search_matches();
    let initial_matches = *state.search_match_count.get();
    assert!(initial_matches >= 3);

    let _ = h.frame();
    state.replace_query.set("Quý 4".to_owned());
    state.replace_next();
    assert_eq!(*state.search_match_count.get(), initial_matches - 1);

    state.replace_all();
    assert_eq!(*state.search_match_count.get(), 0);
    assert!(state.doc_source.get().contains("Quý 4"));

    state.undo();
    assert!(state.doc_source.get().contains("Quý 3"));

    // Move & Delete block + Slide / Outline toggles
    state.move_block_by(1, 1);
    state.move_block_by(2, -1);
    let count_before = state.doc_blocks.get().len();
    state.delete_block_at(1);
    assert!(state.doc_blocks.get().len() < count_before);

    state.doc_view_mode.set(DocViewMode::Slides);
    state.step_slide(1);
    state.doc_show_notes.set(false);
    let _ = h.frame();

    state.show_outline.set(false);
    state.doc_view_mode.set(DocViewMode::Document);
    let _ = h.frame();
}

#[test]
fn storage_save_drag_drop_recent_clipboard_and_exports_round_trip() {
    let state = UiState::new(None);
    let mut h = make_harness(&state);
    let dir = tempfile::tempdir().expect("tempdir");

    // Direct clipboard TSV extract & paste
    let tsv = state
        .extract_sheet_tsv("tbl:q3", true)
        .expect("extract sheet tsv");
    assert!(tsv.contains("=SUM(B2:B3)"));
    assert!(state.paste_clipboard_text(&tsv));
    assert!(state.doc_source.get().contains("tbl:paste-1"));

    // Export all 7 formats
    for (name, fmt) in [
        ("out.html", DemenExportFormat::HtmlDoc),
        ("out-slides.html", DemenExportFormat::HtmlSlides),
        ("out.pdf", DemenExportFormat::PdfDoc),
        ("out-slides.pdf", DemenExportFormat::PdfSlides),
        ("out.docx", DemenExportFormat::Docx),
        ("out.xlsx", DemenExportFormat::Xlsx),
        ("out.pptx", DemenExportFormat::Pptx),
    ] {
        let out_path = dir.path().join(name);
        state.export_to_path(fmt, out_path.to_string_lossy().into_owned());
        assert!(out_path.exists(), "missing export {name}");
        assert!(std::fs::metadata(&out_path).unwrap().len() > 0);
    }

    let demen_path = dir.path().join("demo.demen");
    state.set_storage_policy(StoragePolicy::PlainText);
    state.save_to_path(demen_path.to_string_lossy().into_owned());
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::PlainText);

    let zip_path = dir.path().join("demo-zip.demen");
    state.set_storage_policy(StoragePolicy::AlwaysCompressed);
    state.save_to_path(zip_path.to_string_lossy().into_owned());
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::CompressedZip);

    let recent_cfg = dir.path().join("recent.json");
    record_recent_in(&recent_cfg, &demen_path);
    record_recent_in(&recent_cfg, &zip_path);
    assert_eq!(load_recent_from(&recent_cfg).len(), 2);

    let xlsx_path = dir.path().join("out.xlsx");
    state.new_tab_from_template(DocTemplate::Blank);
    state.handle_dropped_files(vec![
        demen_path.to_string_lossy().into_owned(),
        xlsx_path.to_string_lossy().into_owned(),
    ]);
    assert!(state.tabs_model.get().len() >= 3);
    let _ = h.frame();
}

#[test]
fn embedded_zip_images_and_clipboard_png_render_save_reopen_and_export_html() {
    let state = UiState::new(None);
    let mut h = make_harness(&state);
    let dir = tempfile::tempdir().expect("tempdir");

    // 1. Create a real PNG via dw_doc::encode_bgra_to_png and insert via API + clipboard Bitmap
    let mut raw_bgra = Vec::with_capacity(4 * 4 * 4);
    for _ in 0..16 {
        raw_bgra.extend_from_slice(&[90, 140, 220, 255]);
    }
    let png = dw_doc::encode_bgra_to_png(4, 4, &raw_bgra).expect("encode png");

    let rel1 = state
        .insert_image_bytes("Biểu đồ tăng trưởng.png", "Biểu đồ", png.clone())
        .expect("insert png bytes");
    assert!(rel1.starts_with("assets/"));
    assert!(state.resolve_asset_bitmap(&rel1).is_some());
    assert_eq!(*state.doc_asset_count.get(), 1);
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::CompressedZip);

    // Clipboard image paste
    let bmp = lipos::prelude::Bitmap::from_bgra(4, 4, raw_bgra).expect("bitmap");
    assert!(state.paste_clipboard_image(&bmp));
    assert_eq!(*state.doc_asset_count.get(), 2);

    // Drag & drop an external PNG file
    let drop_png = dir.path().join("photo.png");
    std::fs::write(&drop_png, &png).expect("write drop png");
    state.handle_dropped_files(vec![drop_png.to_string_lossy().into_owned()]);
    assert_eq!(*state.doc_asset_count.get(), 3);

    // Render Document view with inline Markdown image_resolver + Slides view with embedded PNG
    let _doc_frame = h.frame();
    state.doc_view_mode.set(DocViewMode::Slides);
    let _slide_frame = h.frame();

    // Save as `.demen` ZIP even when policy is PlainText (safety fallback packs ZIP with assets!)
    let saved_zip = dir.path().join("with-images.demen");
    state.set_storage_policy(StoragePolicy::PlainText);
    state.save_to_path(saved_zip.to_string_lossy().into_owned());
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::CompressedZip);

    // Export HTML document and verify embedded base64 PNG appears
    let html_out = dir.path().join("doc-with-images.html");
    state.export_to_path(
        DemenExportFormat::HtmlDoc,
        html_out.to_string_lossy().into_owned(),
    );
    let html_text = std::fs::read_to_string(&html_out).expect("read html");
    assert!(html_text.contains("data:image/png;base64,"));

    // Close & reopen saved `.demen` ZIP and verify assets restore cleanly
    let cur_id = *state.active_tab_id.get();
    state.close_tab(cur_id);
    state.open_file_in_tab(saved_zip.to_string_lossy().into_owned());
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::CompressedZip);
    assert_eq!(*state.doc_asset_count.get(), 3);
    assert!(state.resolve_asset_bitmap(&rel1).is_some());
    let _ = h.frame();
}

#[test]
fn fullscreen_slide_presentation_and_keyboard_navigation_work() {
    use lipos::prelude::KeyCode;

    let state = UiState::new(None);
    state.new_tab_from_template(DocTemplate::SlideDeck);
    assert_eq!(*state.doc_view_mode.get(), DocViewMode::Slides);
    assert!(state.doc_slides.get().len() >= 2);
    assert_eq!(*state.doc_active_slide.get(), 0);

    let mut h = make_harness(&state);
    let normal_slide_frame = h.frame();

    // Enter fullscreen presentation mode -> hides chrome and fills viewport cleanly
    state.enter_slide_fullscreen();
    assert!(*state.slide_presentation_fullscreen.get());
    let fullscreen_frame_0 = h.frame();
    assert_ne!(normal_slide_frame, fullscreen_frame_0);

    // Arrow Right / Left / End / Home / N / Escape via ShortcutArea + Harness::press
    h.press(KeyCode::Right);
    assert_eq!(*state.doc_active_slide.get(), 1);
    let fullscreen_frame_1 = h.frame();
    assert_ne!(fullscreen_frame_0, fullscreen_frame_1);

    h.press(KeyCode::Left);
    assert_eq!(*state.doc_active_slide.get(), 0);

    h.press(KeyCode::Space);
    assert_eq!(*state.doc_active_slide.get(), 1);

    h.press(KeyCode::Home);
    assert_eq!(*state.doc_active_slide.get(), 0);

    h.press(KeyCode::End);
    assert_eq!(*state.doc_active_slide.get(), 1);

    // Toggle notes with 'n'
    let before_notes = *state.doc_show_notes.get();
    h.press(KeyCode::Char('n'));
    assert_ne!(*state.doc_show_notes.get(), before_notes);

    // Escape exits fullscreen back to normal Slides view, second Escape returns to Document mode
    h.press(KeyCode::Escape);
    assert!(!*state.slide_presentation_fullscreen.get());
    let _ = h.frame();

    h.press(KeyCode::Escape);
    assert_eq!(*state.doc_view_mode.get(), DocViewMode::Document);
    let _ = h.frame();
}

#[test]
fn unsaved_changes_guard_asset_undo_redo_and_orphan_pruning_work() {
    use dw_ui::state::PendingConfirm;

    let state = UiState::new(None);
    let mut h = make_harness(&state);
    let dir = tempfile::tempdir().expect("tempdir");

    // 1. Insert PNG asset -> dirty tab -> request_close_tab opens confirmation modal instead of closing
    let mut raw_bgra = Vec::with_capacity(4 * 4 * 4);
    for _ in 0..16 {
        raw_bgra.extend_from_slice(&[50, 120, 210, 255]);
    }
    let png = dw_doc::encode_bgra_to_png(4, 4, &raw_bgra).expect("encode png");
    let rel = state
        .insert_image_bytes("chart.png", "Ảnh", png)
        .expect("insert image");
    assert_eq!(*state.doc_asset_count.get(), 1);
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::CompressedZip);
    assert!(*state.doc_dirty.get());

    let tab_id = *state.active_tab_id.get();
    state.request_close_tab(tab_id);
    assert!(matches!(
        *state.pending_confirm.get(),
        Some(PendingConfirm::CloseTab { tab_id: id, .. }) if id == tab_id
    ));
    let _ = h.frame();

    state.cancel_confirm();
    assert!(state.pending_confirm.get().is_none());
    assert_eq!(*state.active_tab_id.get(), tab_id);

    // 2. Undo reverts BOTH markdown source AND embedded ZIP assets + storage mode; Redo restores them
    state.undo();
    assert_eq!(*state.doc_asset_count.get(), 0);
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::PlainText);
    assert!(state.resolve_asset_bitmap(&rel).is_none());

    state.redo();
    assert_eq!(*state.doc_asset_count.get(), 1);
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::CompressedZip);
    assert!(state.resolve_asset_bitmap(&rel).is_some());

    // 3. Deleting the image block and saving prunes unused assets and reverts Auto save to PlainText
    let last_idx = state.doc_blocks.get().len() - 1;
    state.delete_block_at(last_idx);
    let saved_path = dir.path().join("pruned.demen");
    state.set_storage_policy(StoragePolicy::default());
    state.save_to_path(saved_path.to_string_lossy().into_owned());
    assert_eq!(*state.doc_asset_count.get(), 0);
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::PlainText);

    // 4. Confirm discard actually closes a dirty tab
    state.insert_block(InsertBlockKind::Paragraph);
    assert!(*state.doc_dirty.get());
    let cur_id = *state.active_tab_id.get();
    state.request_close_tab(cur_id);
    assert!(state.pending_confirm.get().is_some());
    state.confirm_discard();
    assert!(state.pending_confirm.get().is_none());
    assert_ne!(*state.active_tab_id.get(), cur_id);
    let _ = h.frame();
}

#[test]
fn lipos_chrome_command_palette_escape_cascade_scroll_search_and_prefs_work() {
    use dw_ui::recent::{UiPreferences, load_preferences_from, save_preferences_to};
    use lipos::prelude::KeyCode;

    let state = UiState::new(None);
    let mut h = make_harness(&state);
    let _ = h.frame();

    // 1. SegmentedControl & Export Dropdown two-way sync
    state.set_view_mode_index(DocViewMode::Split.to_index());
    assert_eq!(*state.doc_view_mode.get(), DocViewMode::Split);
    state.doc_view_mode.set(DocViewMode::Document);
    assert_eq!(
        *state.view_mode_index.get(),
        DocViewMode::Document.to_index()
    );

    state.select_export_format_by_label(DemenExportFormat::Docx.label());
    assert_eq!(*state.doc_export_format.get(), DemenExportFormat::Docx);
    assert_eq!(
        state.export_format_label.get().as_str(),
        DemenExportFormat::Docx.label()
    );

    // 2. CommandPalette + global Escape cascade (Palette -> Cell fx -> In-place Block -> Search)
    state.open_search_bar();
    state.select_block(Some(1));
    state.edit_selected_block();
    state.select_cell("tbl:q3".to_owned(), 2, 2, "1200000".to_owned());
    state.open_command_palette();
    let _ = h.frame();
    assert!(*state.show_command_palette.get());

    h.press(KeyCode::Escape);
    assert!(!*state.show_command_palette.get());
    assert!(state.doc_editing_cell.get().is_some());

    h.press(KeyCode::Escape);
    assert!(state.doc_editing_cell.get().is_none());

    state.select_block(Some(1));
    state.edit_selected_block();
    let _ = h.frame();
    assert!(state.doc_editing_block.get().is_some());
    h.press(KeyCode::Escape);
    assert!(state.doc_editing_block.get().is_none());

    assert!(*state.show_search_bar.get());
    h.press(KeyCode::Escape);
    assert!(!*state.show_search_bar.get());

    // 3. AnchoredScrollArea scrolls when clicking a bottom Outline item on a long document
    state.select_block(None);
    for _ in 0..10 {
        state.insert_block(InsertBlockKind::Paragraph);
    }
    state.insert_block(InsertBlockKind::Heading);
    let _ = h.frame();
    let last_outline = {
        let outline = state.doc_outline.get();
        outline.get(outline.len() - 1).expect("last outline item")
    };
    state.select_outline_item(&last_outline);
    let _ = h.frame();
    assert!(
        state.scroll_offset() > 0.0,
        "expected AnchoredScrollArea to scroll to bottom heading, got offset {}",
        state.scroll_offset()
    );

    // 4. Search match stepping updates active index & status label
    state.open_search_bar();
    state.search_query.set("Quý 3".to_owned());
    state.update_search_matches();
    assert!(*state.search_match_count.get() >= 2);
    assert!(state.search_status_label.get().starts_with("1 / "));
    state.step_search_match(1);
    assert_eq!(*state.search_active_index.get(), 1);
    assert!(state.search_status_label.get().starts_with("2 / "));

    // 5. UI preferences round-trip to settings.json
    let dir = tempfile::tempdir().expect("tempdir");
    let cfg = dir.path().join("settings.json");
    let prefs = UiPreferences {
        appearance: AppearancePreset::PaperDark.to_key().to_owned(),
        show_outline: false,
    };
    save_preferences_to(&cfg, &prefs);
    assert_eq!(load_preferences_from(&cfg), prefs);

    // 6. Frontmatter references & References block render cleanly in Document view
    state.new_tab_from_template(DocTemplate::Blank);
    state.doc_source.set(
        "---\ndemen: 1\ntitle: \"Bib Test\"\nreferences:\n  ref-a: \"Nguyễn A (2026). Demen.\"\n---\n\nXem [@ref-a].\n"
            .to_owned(),
    );
    state.refresh_render_only();
    assert_eq!(state.doc_frontmatter_bib.get().len(), 1);
    assert!(state.doc_diagnostics.get().is_empty());
    let _ = h.frame();
}
