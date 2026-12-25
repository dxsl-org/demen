//! Comprehensive headless Lipos `Harness` and integration tests for Demen Office
//! (`.demen` living-document suite: prose, Excel-style grid formulas, math, charts,
//! plots, diagrams, 16:9 slides, multi-tab management, Undo/Redo, and Office interop).

use dw_doc::{DemenExportFormat, StorageMode, StoragePolicy};
use dw_ui::recent::{load_recent_from, record_recent_in};
use dw_ui::state::{DocViewMode, UiDocBlock, UiState};
use dw_ui::templates::{DocTemplate, InsertBlockKind};
use dw_ui::theme::{DEMEN_DESIGN, ThemeMode};
use dw_ui::views;
use lipos::testing::Harness;
use lipos::theme::SystemPalette;

fn make_harness(state: &UiState) -> Harness {
    let mut h = Harness::new(views::root_view(state), (1360, 860));
    h.app().set_design(&DEMEN_DESIGN);
    h.app().follow_palette(state.theme_mode.map(|m| match m {
        ThemeMode::Dark => SystemPalette::Dark,
        _ => SystemPalette::Light,
    }));
    h
}

#[test]
fn launches_directly_into_document_first_editor_with_light_and_dark_themes() {
    let state = UiState::new(None);
    assert_eq!(*state.doc_view_mode.get(), DocViewMode::Document);
    assert!(state.doc_blocks.get().len() >= 5);
    assert!(!state.doc_slides.get().is_empty());
    assert!(state.doc_diagnostics.get().is_empty());

    let mut h = make_harness(&state);
    state.theme_mode.set(ThemeMode::Light);
    let light_frame = h.frame();

    state.theme_mode.set(ThemeMode::Dark);
    let dark_frame = h.frame();

    assert_ne!(light_frame, dark_frame);
}

#[test]
fn multi_tab_lifecycle_preserves_state_and_switches_cleanly() {
    let state = UiState::new(None);
    let mut h = make_harness(&state);
    assert_eq!(state.tabs_model.get().len(), 1);
    let tab1_id = *state.active_tab_id.get();

    // Create Finance & SlideDeck tabs
    state.new_tab_from_template(DocTemplate::FinanceSheet);
    let tab2_id = *state.active_tab_id.get();
    assert_ne!(tab1_id, tab2_id);
    assert_eq!(state.tabs_model.get().len(), 2);
    assert_eq!(*state.doc_view_mode.get(), DocViewMode::Document);
    let _ = h.frame();

    state.new_tab_from_template(DocTemplate::SlideDeck);
    let tab3_id = *state.active_tab_id.get();
    assert_eq!(state.tabs_model.get().len(), 3);
    assert_eq!(*state.doc_view_mode.get(), DocViewMode::Slides);
    let _ = h.frame();

    // Mutate tab3 and verify switching back preserves both tabs independently
    state.insert_block(InsertBlockKind::Paragraph);
    assert!(*state.doc_dirty.get());

    state.switch_tab(tab1_id);
    assert_eq!(*state.active_tab_id.get(), tab1_id);
    assert!(!*state.doc_dirty.get());
    assert_eq!(state.doc_title.get().as_str(), "Báo cáo Tài chính Quý 3");

    state.switch_tab(tab3_id);
    assert!(*state.doc_dirty.get());

    // Close all tabs down to zero -> auto-recreates Blank tab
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

    assert!(
        state.doc_diagnostics.get().is_empty(),
        "unexpected diagnostics after quick inserts: {:?}",
        (0..state.doc_diagnostics.get().len())
            .filter_map(|i| state.doc_diagnostics.get().get(i))
            .collect::<Vec<_>>()
    );
    assert!(state.doc_blocks.get().len() >= InsertBlockKind::ALL.len());
    assert!(!state.doc_slides.get().is_empty());

    // Render all 4 view modes
    for mode in DocViewMode::ALL {
        state.doc_view_mode.set(mode);
        let _ = h.frame();
    }
}

#[test]
fn spreadsheet_grid_edits_rows_cols_and_undo_redo_work() {
    let state = UiState::new(None);
    let mut h = make_harness(&state);

    // 1. Edit cell C2 in tbl:q3 from 1200000 -> 2000000
    state.select_cell("tbl:q3".to_owned(), 2, 2, "1200000".to_owned());
    state.doc_cell_formula.set("2000000".to_owned());
    state.apply_cell_edit();
    assert!(*state.doc_dirty.get());
    assert!(state.doc_source.get().contains("4.100.000") || *state.can_undo.get());

    // Check reactive sheet cell C4 (=SUM(C2:C3)) updated to 4.100.000 ₫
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

    // 2. Add row, add column, delete row
    state.add_row("tbl:q3");
    state.add_column("tbl:q3", "Ghi chú");
    let (hdr_len, row_len) = {
        let blocks_after_add = state.doc_blocks.get();
        (0..blocks_after_add.len())
            .filter_map(|i| blocks_after_add.get(i))
            .find_map(|b| match b {
                UiDocBlock::Sheet {
                    id, headers, rows, ..
                } if id == "tbl:q3" => Some((headers.len(), rows.len())),
                _ => None,
            })
            .expect("tbl:q3 after add")
    };
    assert_eq!(hdr_len, 5);
    assert_eq!(row_len, 4);

    state.delete_row("tbl:q3", 5);
    let row_len_del = {
        let blocks_after_del = state.doc_blocks.get();
        (0..blocks_after_del.len())
            .filter_map(|i| blocks_after_del.get(i))
            .find_map(|b| match b {
                UiDocBlock::Sheet { id, rows, .. } if id == "tbl:q3" => Some(rows.len()),
                _ => None,
            })
            .expect("tbl:q3 after del")
    };
    assert_eq!(row_len_del, 3);

    // 3. Undo back to original 1.200.000 + Redo back cleanly
    while *state.can_undo.get() {
        state.undo();
    }
    let total_restored = {
        let blocks_undone = state.doc_blocks.get();
        (0..blocks_undone.len())
            .filter_map(|i| blocks_undone.get(i))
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
fn inline_block_edit_move_delete_and_outline_toggle_work() {
    let state = UiState::new(None);
    let mut h = make_harness(&state);

    let first_raw = match state.doc_blocks.get().get(1).expect("paragraph block") {
        UiDocBlock::Paragraph { raw_source, .. } => raw_source,
        _ => panic!("expected paragraph at block 1"),
    };
    state.start_block_edit(1, "Đoạn văn bản".to_owned(), first_raw);
    state.doc_block_draft.set("Nội dung đoạn đã được chỉnh sửa.".to_owned());
    state.apply_block_edit();
    assert!(state.doc_source.get().contains("Nội dung đoạn đã được chỉnh sửa."));

    // Move block down and back up
    state.move_block_by(1, 1);
    state.move_block_by(2, -1);

    // Delete block 1
    let count_before = state.doc_blocks.get().len();
    state.delete_block_at(1);
    assert!(state.doc_blocks.get().len() < count_before);

    // Slide & outline toggles
    state.doc_view_mode.set(DocViewMode::Slides);
    state.step_slide(1);
    state.doc_show_notes.set(false);
    let _ = h.frame();

    state.show_outline.set(false);
    state.doc_view_mode.set(DocViewMode::Document);
    let _ = h.frame();
}

#[test]
fn storage_save_drag_drop_recent_smart_paste_and_exports_round_trip() {
    let state = UiState::new(None);
    let mut h = make_harness(&state);
    let dir = tempfile::tempdir().expect("tempdir");

    // Smart copy TSV & smart paste
    state.copy_sheet_tsv("tbl:q3".to_owned(), true);
    let tsv = state.doc_copy_tsv_output.get().clone();
    assert!(tsv.contains("=SUM(B2:B3)"));
    state.doc_paste_input.set(tsv);
    state.apply_smart_paste();
    assert!(state.doc_source.get().contains("tbl:paste-1"));

    // Export all supported backward-compatible formats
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

    // Save `.demen` with PlainText and AlwaysCompressed, then drag-and-drop reopen/import
    let demen_path = dir.path().join("demo.demen");
    state.set_storage_policy(StoragePolicy::PlainText);
    state.save_to_path(demen_path.to_string_lossy().into_owned());
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::PlainText);

    let zip_path = dir.path().join("demo-zip.demen");
    state.set_storage_policy(StoragePolicy::AlwaysCompressed);
    state.save_to_path(zip_path.to_string_lossy().into_owned());
    assert_eq!(*state.doc_storage_mode.get(), StorageMode::CompressedZip);

    // Recent files persistence helper
    let recent_cfg = dir.path().join("recent.json");
    record_recent_in(&recent_cfg, &demen_path);
    record_recent_in(&recent_cfg, &zip_path);
    let recents = load_recent_from(&recent_cfg);
    assert_eq!(recents.len(), 2);

    // Drop XLSX + DOCX + .demen files onto DropArea handler
    let xlsx_path = dir.path().join("out.xlsx");
    state.new_tab_from_template(DocTemplate::Blank);
    state.handle_dropped_files(vec![
        demen_path.to_string_lossy().into_owned(),
        xlsx_path.to_string_lossy().into_owned(),
    ]);
    assert!(state.tabs_model.get().len() >= 3);
    let _ = h.frame();
}
