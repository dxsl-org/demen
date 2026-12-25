//! Reactive state, multi-tab workspace, undo/redo, ZIP image assets,
//! fullscreen slide presentation, search/replace, and `.demen` office actions.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::rc::Rc;

use dw_doc::{
    DemenContainer, DemenExportFormat, StorageMode, StoragePolicy, add_asset, add_sheet_column,
    add_sheet_row, calc::col_to_letters, delete_block, delete_sheet_column, delete_sheet_row,
    encode_bgra_to_png, insert_block_after, move_block, rasterize_svg_to_bgra,
    replace_block_source, set_sheet_column_format, update_frontmatter_title,
};
use lipos::model::{ModelRc, VecModel};
use lipos::prelude::{Bitmap, FocusHandle, Signal};
use lipos::theme::SystemPalette;

use crate::document_engine::{
    self, DocumentSnapshot, OutlineItem, RenderedBlock, SheetCellView,
};
use crate::recent;
use crate::runtime::{DialogBridge, UiMsg};
use crate::templates::{DocTemplate, InsertBlockKind};
use crate::theme::AppearancePreset;

const MAX_UNDO: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DocViewMode {
    #[default]
    Document,
    Split,
    Source,
    Slides,
}

impl DocViewMode {
    pub const ALL: [DocViewMode; 4] = [
        DocViewMode::Document,
        DocViewMode::Split,
        DocViewMode::Source,
        DocViewMode::Slides,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DocViewMode::Document => "Tài liệu",
            DocViewMode::Split => "Chia đôi",
            DocViewMode::Source => "Mã nguồn",
            DocViewMode::Slides => "Trình chiếu",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabSummary {
    pub id: u64,
    pub title: String,
    pub dirty: bool,
    pub active: bool,
}

#[derive(Clone)]
pub struct DocumentTab {
    pub id: u64,
    pub title: String,
    pub path: Option<String>,
    pub source: String,
    pub assets: BTreeMap<String, Vec<u8>>,
    pub storage_mode: StorageMode,
    pub storage_policy: StoragePolicy,
    pub dirty: bool,
    pub view_mode: DocViewMode,
    pub active_slide: usize,
    pub selected_block: Option<usize>,
    pub undo_stack: Vec<String>,
    pub redo_stack: Vec<String>,
}

#[derive(Clone)]
pub enum UiDocBlock {
    Heading {
        block_index: usize,
        raw_source: String,
        level: u8,
        text: String,
        slide_marker: bool,
    },
    Paragraph {
        block_index: usize,
        raw_source: String,
        text: String,
    },
    Sheet {
        block_index: usize,
        raw_source: String,
        id: String,
        title: Option<String>,
        headers: Vec<String>,
        rows: Vec<Vec<SheetCellView>>,
    },
    Visual {
        block_index: usize,
        raw_source: String,
        id: String,
        kind: String,
        title: Option<String>,
        bitmap: Option<Bitmap>,
        width: f32,
        height: f32,
        error: Option<String>,
    },
    Code {
        block_index: usize,
        raw_source: String,
        lang: String,
        body: String,
    },
    SlideRef {
        block_index: usize,
        raw_source: String,
        slide_index: usize,
        title: String,
        layout: String,
    },
    ThematicBreak {
        block_index: usize,
        raw_source: String,
    },
}

impl UiDocBlock {
    pub fn block_index(&self) -> usize {
        match self {
            UiDocBlock::Heading { block_index, .. }
            | UiDocBlock::Paragraph { block_index, .. }
            | UiDocBlock::Sheet { block_index, .. }
            | UiDocBlock::Visual { block_index, .. }
            | UiDocBlock::Code { block_index, .. }
            | UiDocBlock::SlideRef { block_index, .. }
            | UiDocBlock::ThematicBreak { block_index, .. } => *block_index,
        }
    }

    pub fn raw_source(&self) -> &str {
        match self {
            UiDocBlock::Heading { raw_source, .. }
            | UiDocBlock::Paragraph { raw_source, .. }
            | UiDocBlock::Sheet { raw_source, .. }
            | UiDocBlock::Visual { raw_source, .. }
            | UiDocBlock::Code { raw_source, .. }
            | UiDocBlock::SlideRef { raw_source, .. }
            | UiDocBlock::ThematicBreak { raw_source, .. } => raw_source,
        }
    }

    pub fn edit_label(&self) -> String {
        match self {
            UiDocBlock::Heading { level, .. } => format!("Tiêu đề H{level}"),
            UiDocBlock::Paragraph { .. } => "Đoạn văn bản".to_owned(),
            UiDocBlock::Sheet { id, .. } => format!("Bảng {id}"),
            UiDocBlock::Visual { id, .. } => id.clone(),
            UiDocBlock::Code { lang, .. } => format!("Khối mã {lang}"),
            UiDocBlock::SlideRef { slide_index, .. } => format!("Slide #{}", slide_index + 1),
            UiDocBlock::ThematicBreak { .. } => "Đường phân cách".to_owned(),
        }
    }
}

#[derive(Clone)]
pub struct UiSlideItem {
    pub index: usize,
    pub id: String,
    pub title: String,
    pub layout: String,
    pub notes: Option<String>,
    pub bitmap: Option<Bitmap>,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveCellEdit {
    pub sheet_id: String,
    pub row: usize,
    pub col: usize,
    pub col_letter: String,
    pub coord_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveBlockEdit {
    pub block_index: usize,
    pub label: String,
}

/// Central reactive UI state for the Demen Office window.
#[derive(Clone)]
pub struct UiState {
    pub bridge: Option<DialogBridge>,
    pub appearance: Signal<AppearancePreset>,
    pub system_palette: Signal<SystemPalette>,
    pub toast_message: Signal<String>,
    pub toast_is_error: Signal<bool>,

    // Focus handles for instant keyboard ergonomics
    pub formula_focus: FocusHandle,
    pub block_editor_focus: FocusHandle,
    pub search_focus: FocusHandle,

    // Multi-tab document state
    pub next_tab_id: Rc<RefCell<u64>>,
    pub tabs: Rc<RefCell<Vec<DocumentTab>>>,
    pub active_tab_id: Signal<u64>,
    pub tabs_model: Signal<ModelRc<TabSummary>>,

    // Active tab reactive signals & decoded ZIP image cache
    pub doc_path: Signal<Option<String>>,
    pub doc_title: Signal<String>,
    pub doc_source: Signal<String>,
    pub doc_storage_mode: Signal<StorageMode>,
    pub doc_storage_policy: Signal<StoragePolicy>,
    pub doc_dirty: Signal<bool>,
    pub doc_view_mode: Signal<DocViewMode>,
    pub doc_blocks: Signal<ModelRc<UiDocBlock>>,
    pub doc_outline: Signal<ModelRc<OutlineItem>>,
    pub doc_diagnostics: Signal<ModelRc<String>>,
    pub doc_slides: Signal<ModelRc<UiSlideItem>>,
    pub doc_active_slide: Signal<usize>,
    pub doc_selected_block: Signal<Option<usize>>,
    pub doc_stats_line: Signal<String>,
    pub doc_asset_bitmaps: Rc<RefCell<HashMap<String, Bitmap>>>,
    pub doc_asset_count: Signal<usize>,
    pub slide_presentation_fullscreen: Signal<bool>,

    // Contextual editors & drawers
    pub doc_editing_cell: Signal<Option<ActiveCellEdit>>,
    pub doc_cell_formula: Signal<String>,
    pub doc_editing_block: Signal<Option<ActiveBlockEdit>>,
    pub doc_block_draft: Signal<String>,
    pub doc_show_notes: Signal<bool>,
    pub show_outline: Signal<bool>,
    pub show_recent_drawer: Signal<bool>,
    pub show_interop_drawer: Signal<bool>,
    pub show_search_bar: Signal<bool>,
    pub search_query: Signal<String>,
    pub replace_query: Signal<String>,
    pub search_match_count: Signal<usize>,
    pub recent_paths: Signal<ModelRc<String>>,
    pub doc_paste_input: Signal<String>,
    pub doc_copy_tsv_output: Signal<String>,
    pub doc_export_format: Signal<DemenExportFormat>,
    pub can_undo: Signal<bool>,
    pub can_redo: Signal<bool>,
}

impl Default for UiState {
    fn default() -> Self {
        Self::new(None)
    }
}

impl UiState {
    pub fn new(bridge: Option<DialogBridge>) -> Self {
        let starter_src = DocTemplate::MixedReport.source();
        let initial_tab = DocumentTab {
            id: 1,
            title: "Báo cáo Tài chính Quý 3".to_owned(),
            path: None,
            source: starter_src.clone(),
            assets: BTreeMap::new(),
            storage_mode: StorageMode::PlainText,
            storage_policy: StoragePolicy::default(),
            dirty: false,
            view_mode: DocViewMode::Document,
            active_slide: 0,
            selected_block: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };

        let state = Self {
            bridge,
            appearance: Signal::new(AppearancePreset::CellosLight),
            system_palette: Signal::new(SystemPalette::Light),
            toast_message: Signal::new(String::new()),
            toast_is_error: Signal::new(false),

            formula_focus: FocusHandle::new(),
            block_editor_focus: FocusHandle::new(),
            search_focus: FocusHandle::new(),

            next_tab_id: Rc::new(RefCell::new(2)),
            tabs: Rc::new(RefCell::new(vec![initial_tab])),
            active_tab_id: Signal::new(1),
            tabs_model: Signal::new(ModelRc::new(VecModel::default())),

            doc_path: Signal::new(None),
            doc_title: Signal::new("Báo cáo Tài chính Quý 3".to_owned()),
            doc_source: Signal::new(starter_src),
            doc_storage_mode: Signal::new(StorageMode::PlainText),
            doc_storage_policy: Signal::new(StoragePolicy::default()),
            doc_dirty: Signal::new(false),
            doc_view_mode: Signal::new(DocViewMode::Document),
            doc_blocks: Signal::new(ModelRc::new(VecModel::default())),
            doc_outline: Signal::new(ModelRc::new(VecModel::default())),
            doc_diagnostics: Signal::new(ModelRc::new(VecModel::default())),
            doc_slides: Signal::new(ModelRc::new(VecModel::default())),
            doc_active_slide: Signal::new(0),
            doc_selected_block: Signal::new(None),
            doc_stats_line: Signal::new(String::new()),
            doc_asset_bitmaps: Rc::new(RefCell::new(HashMap::new())),
            doc_asset_count: Signal::new(0),
            slide_presentation_fullscreen: Signal::new(false),

            doc_editing_cell: Signal::new(None),
            doc_cell_formula: Signal::new(String::new()),
            doc_editing_block: Signal::new(None),
            doc_block_draft: Signal::new(String::new()),
            doc_show_notes: Signal::new(true),
            show_outline: Signal::new(true),
            show_recent_drawer: Signal::new(false),
            show_interop_drawer: Signal::new(false),
            show_search_bar: Signal::new(false),
            search_query: Signal::new(String::new()),
            replace_query: Signal::new(String::new()),
            search_match_count: Signal::new(0),
            recent_paths: Signal::new(ModelRc::new(VecModel::default())),
            doc_paste_input: Signal::new(String::new()),
            doc_copy_tsv_output: Signal::new(String::new()),
            doc_export_format: Signal::new(DemenExportFormat::default()),
            can_undo: Signal::new(false),
            can_redo: Signal::new(false),
        };

        state.refresh_render_only();
        state.rebuild_tabs_model();
        state
    }

    pub fn resolved_palette(&self) -> SystemPalette {
        let sys = *self.system_palette.get();
        self.appearance.get().palette(sys)
    }

    pub fn is_dark(&self) -> bool {
        let sys = *self.system_palette.get();
        self.appearance.get().is_dark(sys)
    }

    pub fn set_appearance(&self, preset: AppearancePreset) {
        self.appearance.set(preset);
        self.refresh_render_only();
    }

    pub fn cycle_appearance(&self) {
        let next = self.appearance.get().next();
        self.set_appearance(next);
    }

    pub fn show_toast(&self, msg: impl Into<String>, is_error: bool) {
        self.toast_is_error.set(is_error);
        self.toast_message.set(msg.into());
    }

    pub fn clear_toast(&self) {
        self.toast_message.set(String::new());
        self.toast_is_error.set(false);
    }

    pub fn load_recent(&self) {
        let items = recent::load_recent_paths();
        self.recent_paths.set(ModelRc::new(VecModel::from(items)));
    }

    // --- Tab Management & Asset Cache ---

    fn alloc_tab_id(&self) -> u64 {
        let mut next = self.next_tab_id.borrow_mut();
        let id = *next;
        *next += 1;
        id
    }

    fn active_tab_assets(&self) -> BTreeMap<String, Vec<u8>> {
        let active_id = *self.active_tab_id.get();
        self.tabs
            .borrow()
            .iter()
            .find(|t| t.id == active_id)
            .map(|t| t.assets.clone())
            .unwrap_or_default()
    }

    fn rebuild_asset_bitmap_cache(&self) {
        let assets = self.active_tab_assets();
        let mut cache = self.doc_asset_bitmaps.borrow_mut();
        cache.clear();
        for (path, bytes) in &assets {
            if let Some(bmp) = document_engine::decode_asset_bitmap(path, bytes) {
                cache.insert(path.clone(), bmp);
            }
        }
        self.doc_asset_count.set(assets.len());
    }

    pub fn resolve_asset_bitmap(&self, src: &str) -> Option<Bitmap> {
        let clean = src.trim().trim_start_matches("./");
        let cache = self.doc_asset_bitmaps.borrow();
        if let Some(bmp) = cache.get(clean) {
            return Some(bmp.clone());
        }
        if !clean.starts_with("assets/") {
            let prefixed = format!("assets/{clean}");
            if let Some(bmp) = cache.get(&prefixed) {
                return Some(bmp.clone());
            }
        }
        None
    }

    fn sync_active_tab_from_signals(&self) {
        let active_id = *self.active_tab_id.get();
        let mut tabs = self.tabs.borrow_mut();
        if let Some(tab) = tabs.iter_mut().find(|t| t.id == active_id) {
            tab.title = self.doc_title.get().clone();
            tab.path = self.doc_path.get().clone();
            tab.source = self.doc_source.get().clone();
            tab.storage_mode = *self.doc_storage_mode.get();
            tab.storage_policy = *self.doc_storage_policy.get();
            tab.dirty = *self.doc_dirty.get();
            tab.view_mode = *self.doc_view_mode.get();
            tab.active_slide = *self.doc_active_slide.get();
            tab.selected_block = *self.doc_selected_block.get();
        }
    }

    fn load_tab_into_signals(&self, tab: &DocumentTab) {
        self.active_tab_id.set(tab.id);
        self.doc_title.set(tab.title.clone());
        self.doc_path.set(tab.path.clone());
        self.doc_source.set(tab.source.clone());
        self.doc_storage_mode.set(tab.storage_mode);
        self.doc_storage_policy.set(tab.storage_policy);
        self.doc_dirty.set(tab.dirty);
        self.doc_view_mode.set(tab.view_mode);
        self.doc_active_slide.set(tab.active_slide);
        self.doc_selected_block.set(tab.selected_block);
        self.can_undo.set(!tab.undo_stack.is_empty());
        self.can_redo.set(!tab.redo_stack.is_empty());
        self.doc_editing_cell.set(None);
        self.doc_cell_formula.set(String::new());
        self.doc_editing_block.set(None);
        self.doc_block_draft.set(String::new());
        self.slide_presentation_fullscreen.set(false);
        self.rebuild_asset_bitmap_cache();
        self.update_search_matches();
    }

    fn rebuild_tabs_model(&self) {
        let active_id = *self.active_tab_id.get();
        let summaries: Vec<TabSummary> = self
            .tabs
            .borrow()
            .iter()
            .map(|t| TabSummary {
                id: t.id,
                title: t.title.clone(),
                dirty: t.dirty,
                active: t.id == active_id,
            })
            .collect();
        self.tabs_model.set(ModelRc::new(VecModel::from(summaries)));
    }

    pub fn new_tab_from_template(&self, template: DocTemplate) {
        self.sync_active_tab_from_signals();
        let id = self.alloc_tab_id();
        let view_mode = match template {
            DocTemplate::SlideDeck => DocViewMode::Slides,
            _ => DocViewMode::Document,
        };
        let tab = DocumentTab {
            id,
            title: template.title().to_owned(),
            path: None,
            source: template.source(),
            assets: BTreeMap::new(),
            storage_mode: StorageMode::PlainText,
            storage_policy: StoragePolicy::default(),
            dirty: false,
            view_mode,
            active_slide: 0,
            selected_block: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        self.tabs.borrow_mut().push(tab.clone());
        self.load_tab_into_signals(&tab);
        self.refresh_render_only();
        self.rebuild_tabs_model();
        self.show_recent_drawer.set(false);
    }

    pub fn switch_tab(&self, tab_id: u64) {
        if *self.active_tab_id.get() == tab_id {
            return;
        }
        self.sync_active_tab_from_signals();
        let found = self
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == tab_id)
            .cloned();
        if let Some(tab) = found {
            self.load_tab_into_signals(&tab);
            self.refresh_render_only();
            self.rebuild_tabs_model();
        }
    }

    pub fn close_tab(&self, tab_id: u64) {
        self.sync_active_tab_from_signals();
        let next_tab = {
            let mut tabs = self.tabs.borrow_mut();
            let Some(pos) = tabs.iter().position(|t| t.id == tab_id) else {
                return;
            };
            tabs.remove(pos);
            if tabs.is_empty() {
                let fresh_id = self.alloc_tab_id();
                let blank = DocumentTab {
                    id: fresh_id,
                    title: DocTemplate::Blank.title().to_owned(),
                    path: None,
                    source: DocTemplate::Blank.source(),
                    assets: BTreeMap::new(),
                    storage_mode: StorageMode::PlainText,
                    storage_policy: StoragePolicy::default(),
                    dirty: false,
                    view_mode: DocViewMode::Document,
                    active_slide: 0,
                    selected_block: None,
                    undo_stack: Vec::new(),
                    redo_stack: Vec::new(),
                };
                tabs.push(blank.clone());
                Some(blank)
            } else if *self.active_tab_id.get() == tab_id {
                let idx = pos.min(tabs.len() - 1);
                Some(tabs[idx].clone())
            } else {
                None
            }
        };

        if let Some(tab) = next_tab {
            self.load_tab_into_signals(&tab);
            self.refresh_render_only();
        }
        self.rebuild_tabs_model();
    }

    /// Opens a `.demen`/`.md` file, imports an Office file, or embeds a dropped image into the
    /// active document tab. Focuses an existing tab if a document path is already open.
    pub fn open_file_in_tab(&self, path: String) {
        let lower = path.to_ascii_lowercase();
        if is_image_ext(&lower) {
            self.insert_image_from_path(&path);
            return;
        }

        self.sync_active_tab_from_signals();

        let existing_id = self.tabs.borrow().iter().find_map(|t| {
            t.path.as_ref().and_then(|p| {
                let same = if cfg!(windows) {
                    p.eq_ignore_ascii_case(&path)
                } else {
                    p == &path
                };
                same.then_some(t.id)
            })
        });
        if let Some(id) = existing_id {
            self.switch_tab(id);
            return;
        }

        let dark = self.is_dark();

        if lower.ends_with(".demen") || lower.ends_with(".md") {
            match document_engine::open_demen_file(Path::new(&path), dark) {
                Ok((container, snapshot)) => {
                    let id = self.alloc_tab_id();
                    let tab = DocumentTab {
                        id,
                        title: snapshot.title.clone(),
                        path: Some(path.clone()),
                        source: container.source,
                        assets: container.assets,
                        storage_mode: container.mode,
                        storage_policy: StoragePolicy::default(),
                        dirty: false,
                        view_mode: DocViewMode::Document,
                        active_slide: 0,
                        selected_block: None,
                        undo_stack: Vec::new(),
                        redo_stack: Vec::new(),
                    };
                    self.tabs.borrow_mut().push(tab.clone());
                    self.load_tab_into_signals(&tab);
                    self.apply_snapshot(snapshot);
                    self.rebuild_tabs_model();
                    let recent_list = recent::record_recent_path(Path::new(&path));
                    self.recent_paths.set(ModelRc::new(VecModel::from(recent_list)));
                    self.show_recent_drawer.set(false);
                    self.show_toast(format!("Đã mở {path}"), false);
                }
                Err(e) => self.show_toast(format!("Không mở được tệp: {e}"), true),
            }
        } else if lower.ends_with(".xlsx")
            || lower.ends_with(".docx")
            || lower.ends_with(".pptx")
            || lower.ends_with(".csv")
            || lower.ends_with(".tsv")
        {
            match document_engine::import_office_to_demen(Path::new(&path), dark) {
                Ok((container, snapshot)) => {
                    let id = self.alloc_tab_id();
                    let file_stem = Path::new(&path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Tài liệu nhập")
                        .to_owned();
                    let title = if snapshot.title == "Tài liệu .demen" {
                        file_stem
                    } else {
                        snapshot.title.clone()
                    };
                    let tab = DocumentTab {
                        id,
                        title: title.clone(),
                        path: None,
                        source: container.source,
                        assets: container.assets,
                        storage_mode: StorageMode::PlainText,
                        storage_policy: StoragePolicy::default(),
                        dirty: true,
                        view_mode: if lower.ends_with(".pptx") && !snapshot.slides.is_empty() {
                            DocViewMode::Slides
                        } else {
                            DocViewMode::Document
                        },
                        active_slide: 0,
                        selected_block: None,
                        undo_stack: Vec::new(),
                        redo_stack: Vec::new(),
                    };
                    self.tabs.borrow_mut().push(tab.clone());
                    self.load_tab_into_signals(&tab);
                    self.apply_snapshot(snapshot);
                    self.doc_title.set(title);
                    self.sync_active_tab_from_signals();
                    self.rebuild_tabs_model();
                    self.show_recent_drawer.set(false);
                    self.show_toast(
                        format!("Đã nhập {path} thành tài liệu .demen chưa lưu."),
                        false,
                    );
                }
                Err(e) => self.show_toast(format!("Lỗi nhập tệp: {e}"), true),
            }
        } else {
            self.show_toast(
                format!(
                    "Định dạng chưa hỗ trợ: {path}. Hỗ trợ .demen, .md, .png/.jpg/.webp/.svg, .xlsx, .docx, .pptx, .csv."
                ),
                true,
            );
        }
    }

    pub fn handle_dropped_files(&self, paths: Vec<String>) {
        for path in paths {
            self.open_file_in_tab(path);
        }
    }

    // --- Embedded `.demen` ZIP Image Assets ---

    /// Embeds raw image bytes (`PNG`/`JPEG`/`WebP`/`SVG`) into the active tab's ZIP `assets/`
    /// map, caches the decoded Lipos `Bitmap`, and inserts `![alt](assets/...)` into `.demen`.
    pub fn insert_image_bytes(
        &self,
        suggested_name: &str,
        alt_text: &str,
        bytes: Vec<u8>,
    ) -> Option<String> {
        let preview_path = format!(
            "assets/{}",
            Path::new(suggested_name)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("image.png")
        );
        let Some(bitmap) = document_engine::decode_asset_bitmap(&preview_path, &bytes) else {
            self.show_toast(
                "Không giải mã được tệp ảnh (hỗ trợ PNG, JPEG, WebP, SVG).",
                true,
            );
            return None;
        };

        let (rel_path, asset_total) = {
            let active_id = *self.active_tab_id.get();
            let mut tabs = self.tabs.borrow_mut();
            let tab = tabs.iter_mut().find(|t| t.id == active_id)?;
            let rel = add_asset(&mut tab.assets, suggested_name, bytes);
            tab.storage_mode = StorageMode::CompressedZip;
            (rel, tab.assets.len())
        };

        self.doc_asset_bitmaps
            .borrow_mut()
            .insert(rel_path.clone(), bitmap);
        self.doc_asset_count.set(asset_total);
        self.doc_storage_mode.set(StorageMode::CompressedZip);

        let clean_alt = alt_text.replace(['[', ']', '\r', '\n'], " ");
        let snippet = format!("![{}]({rel_path})", clean_alt.trim());

        let source = self.doc_source.get().clone();
        let after = *self.doc_selected_block.get();
        match insert_block_after(&source, after, &snippet) {
            Ok(updated) => {
                let inserted_idx = after.map(|i| i + 1).or_else(|| {
                    dw_doc::parse(&updated)
                        .ok()
                        .and_then(|d| d.blocks.len().checked_sub(1))
                });
                self.doc_selected_block.set(inserted_idx);
                self.commit_source_change(updated, true);
                self.show_toast(
                    format!("Đã chèn {rel_path} (sẽ tự đóng gói ZIP khi lưu .demen)."),
                    false,
                );
                Some(rel_path)
            }
            Err(e) => {
                self.show_toast(format!("Không chèn được thẻ ảnh: {e}"), true);
                None
            }
        }
    }

    pub fn insert_image_from_path(&self, path: &str) {
        let p = Path::new(path);
        let bytes = match std::fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                self.show_toast(format!("Không đọc được ảnh {path}: {e}"), true);
                return;
            }
        };
        let suggested = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("image.png");
        let alt = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Ảnh minh họa");
        let _ = self.insert_image_bytes(suggested, alt, bytes);
    }

    pub fn paste_clipboard_image(&self, bmp: &Bitmap) -> bool {
        match encode_bgra_to_png(bmp.width(), bmp.height(), bmp.pixels()) {
            Ok(png_bytes) => self
                .insert_image_bytes("clipboard.png", "Ảnh chụp màn hình", png_bytes)
                .is_some(),
            Err(e) => {
                self.show_toast(format!("Không mã hóa được ảnh Clipboard: {e}"), true);
                false
            }
        }
    }

    // --- Undo / Redo & Source Mutations ---

    fn push_undo_snapshot(&self, previous_source: String) {
        let active_id = *self.active_tab_id.get();
        let mut tabs = self.tabs.borrow_mut();
        if let Some(tab) = tabs.iter_mut().find(|t| t.id == active_id) {
            if tab.undo_stack.last().is_some_and(|s| s == &previous_source) {
                return;
            }
            if tab.undo_stack.len() >= MAX_UNDO {
                tab.undo_stack.remove(0);
            }
            tab.undo_stack.push(previous_source);
            tab.redo_stack.clear();
            self.can_undo.set(true);
            self.can_redo.set(false);
        }
    }

    fn commit_source_change(&self, new_source: String, push_undo: bool) {
        let prev = self.doc_source.get().clone();
        if prev == new_source {
            return;
        }
        if push_undo {
            self.push_undo_snapshot(prev);
        }
        self.doc_source.set(new_source);
        self.doc_dirty.set(true);
        self.refresh_render_only();
        self.update_search_matches();
        self.sync_active_tab_from_signals();
        self.rebuild_tabs_model();
    }

    pub fn on_source_edited(&self) {
        let new_src = self.doc_source.get().clone();
        let active_id = *self.active_tab_id.get();
        {
            let mut tabs = self.tabs.borrow_mut();
            if let Some(tab) = tabs.iter_mut().find(|t| t.id == active_id) {
                if tab.source == new_src {
                    return;
                }
                let boundary = tab.undo_stack.is_empty()
                    || tab.source.lines().count() != new_src.lines().count()
                    || new_src.len().abs_diff(tab.source.len()) >= 16;
                if boundary {
                    let prev = tab.source.clone();
                    if tab.undo_stack.len() >= MAX_UNDO {
                        tab.undo_stack.remove(0);
                    }
                    tab.undo_stack.push(prev);
                    tab.redo_stack.clear();
                }
                tab.source = new_src;
                tab.dirty = true;
                self.can_undo.set(!tab.undo_stack.is_empty());
                self.can_redo.set(!tab.redo_stack.is_empty());
            }
        }
        self.doc_dirty.set(true);
        self.refresh_render_only();
        self.update_search_matches();
        self.sync_active_tab_from_signals();
        self.rebuild_tabs_model();
    }

    pub fn undo(&self) {
        let active_id = *self.active_tab_id.get();
        let restored = {
            let mut tabs = self.tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == active_id) else {
                return;
            };
            let Some(prev) = tab.undo_stack.pop() else {
                return;
            };
            let cur = self.doc_source.get().clone();
            tab.redo_stack.push(cur);
            tab.source = prev.clone();
            tab.dirty = true;
            self.can_undo.set(!tab.undo_stack.is_empty());
            self.can_redo.set(true);
            prev
        };
        self.doc_editing_cell.set(None);
        self.doc_editing_block.set(None);
        self.doc_source.set(restored);
        self.doc_dirty.set(true);
        self.refresh_render_only();
        self.update_search_matches();
        self.sync_active_tab_from_signals();
        self.rebuild_tabs_model();
    }

    pub fn redo(&self) {
        let active_id = *self.active_tab_id.get();
        let restored = {
            let mut tabs = self.tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == active_id) else {
                return;
            };
            let Some(next) = tab.redo_stack.pop() else {
                return;
            };
            let cur = self.doc_source.get().clone();
            tab.undo_stack.push(cur);
            tab.source = next.clone();
            tab.dirty = true;
            self.can_undo.set(true);
            self.can_redo.set(!tab.redo_stack.is_empty());
            next
        };
        self.doc_editing_cell.set(None);
        self.doc_editing_block.set(None);
        self.doc_source.set(restored);
        self.doc_dirty.set(true);
        self.refresh_render_only();
        self.update_search_matches();
        self.sync_active_tab_from_signals();
        self.rebuild_tabs_model();
    }

    // --- Search & Replace ---

    pub fn open_search_bar(&self) {
        self.show_search_bar.set(true);
        self.update_search_matches();
        self.search_focus.focus();
    }

    pub fn update_search_matches(&self) {
        let needle = self.search_query.get().clone();
        if needle.is_empty() {
            self.search_match_count.set(0);
            return;
        }
        let haystack = self.doc_source.get().clone();
        let count = count_case_insensitive(&haystack, &needle);
        self.search_match_count.set(count);
    }

    pub fn replace_next(&self) {
        let needle = self.search_query.get().clone();
        if needle.is_empty() {
            return;
        }
        let replacement = self.replace_query.get().clone();
        let haystack = self.doc_source.get().clone();
        let Some((start, end)) = find_next_case_insensitive(&haystack, &needle) else {
            self.show_toast("Không tìm thấy chuỗi cần thay thế.", true);
            return;
        };
        let mut updated = String::with_capacity(haystack.len() + replacement.len());
        updated.push_str(&haystack[..start]);
        updated.push_str(&replacement);
        updated.push_str(&haystack[end..]);
        self.commit_source_change(updated, true);
    }

    pub fn replace_all(&self) {
        let needle = self.search_query.get().clone();
        if needle.is_empty() {
            return;
        }
        let replacement = self.replace_query.get().clone();
        let haystack = self.doc_source.get().clone();
        let (updated, count) = replace_all_case_insensitive(&haystack, &needle, &replacement);
        if count == 0 {
            self.show_toast("Không tìm thấy kết quả khớp.", true);
            return;
        }
        self.commit_source_change(updated, true);
        self.show_toast(format!("Đã thay thế {count} vị trí."), false);
    }

    // --- Interactive Sheet Grid, Formats & Cell Formula Editing ---

    pub fn select_cell(&self, sheet_id: String, row: usize, col: usize, raw: String) {
        let col_letter = col_to_letters(col);
        let coord_label = format!("{sheet_id}!{col_letter}{row}");
        self.doc_editing_block.set(None);
        self.doc_editing_cell.set(Some(ActiveCellEdit {
            sheet_id,
            row,
            col,
            col_letter,
            coord_label,
        }));
        self.doc_cell_formula.set(raw);
        self.formula_focus.focus();
    }

    pub fn apply_cell_edit(&self) {
        let Some(target) = self.doc_editing_cell.get().clone() else {
            return;
        };
        let new_raw = self.doc_cell_formula.get().clone();
        let source = self.doc_source.get().clone();
        let assets = self.active_tab_assets();
        let dark = self.is_dark();

        match document_engine::edit_cell_and_render(
            &source,
            &assets,
            &target.sheet_id,
            target.row,
            target.col,
            &new_raw,
            dark,
        ) {
            Ok((updated, snapshot)) => {
                self.push_undo_snapshot(source);
                self.doc_source.set(updated);
                self.doc_dirty.set(true);
                self.apply_snapshot(snapshot);
                self.update_search_matches();
                self.sync_active_tab_from_signals();
                self.rebuild_tabs_model();
            }
            Err(e) => self.show_toast(format!("Không sửa được ô: {e}"), true),
        }
    }

    /// Applies current formula-bar edit and moves selection down one row in the same column.
    pub fn apply_cell_edit_and_advance(&self) {
        let Some(target) = self.doc_editing_cell.get().clone() else {
            return;
        };
        self.apply_cell_edit();
        let next_row = target.row + 1;
        let next_raw = {
            let blocks = self.doc_blocks.get();
            (0..blocks.len()).filter_map(|i| blocks.get(i)).find_map(|b| match b {
                UiDocBlock::Sheet { id, rows, .. } if id == target.sheet_id => {
                    rows.get(next_row - 2)
                        .and_then(|r| r.get(target.col))
                        .map(|c| c.raw.clone())
                }
                _ => None,
            })
        };
        if let Some(raw) = next_raw {
            self.select_cell(target.sheet_id, next_row, target.col, raw);
        }
    }

    pub fn add_row(&self, sheet_id: &str) {
        let source = self.doc_source.get().clone();
        match add_sheet_row(&source, sheet_id, None) {
            Ok(updated) => {
                self.commit_source_change(updated, true);
                self.show_toast(format!("Đã thêm dòng mới vào bảng {sheet_id}."), false);
            }
            Err(e) => self.show_toast(format!("Không thêm được dòng: {e}"), true),
        }
    }

    pub fn add_column(&self, sheet_id: &str, header_name: &str) {
        let source = self.doc_source.get().clone();
        match add_sheet_column(&source, sheet_id, header_name) {
            Ok(updated) => {
                self.commit_source_change(updated, true);
                self.show_toast(format!("Đã thêm cột mới vào bảng {sheet_id}."), false);
            }
            Err(e) => self.show_toast(format!("Không thêm được cột: {e}"), true),
        }
    }

    pub fn delete_row(&self, sheet_id: &str, row_1based: usize) {
        let source = self.doc_source.get().clone();
        match delete_sheet_row(&source, sheet_id, row_1based) {
            Ok(updated) => {
                if let Some(editing) = self.doc_editing_cell.get().clone()
                    && editing.sheet_id == sheet_id
                    && editing.row == row_1based
                {
                    self.doc_editing_cell.set(None);
                }
                self.commit_source_change(updated, true);
                self.show_toast(format!("Đã xóa dòng {row_1based} trong {sheet_id}."), false);
            }
            Err(e) => self.show_toast(format!("Không xóa được dòng: {e}"), true),
        }
    }

    pub fn delete_last_row(&self, sheet_id: &str) {
        let source = self.doc_source.get().clone();
        let row_to_delete = self
            .doc_editing_cell
            .get()
            .as_ref()
            .filter(|c| c.sheet_id == sheet_id && c.row >= 2)
            .map(|c| c.row)
            .or_else(|| {
                dw_doc::parse(&source).ok().and_then(|doc| {
                    doc.blocks.iter().find_map(|b| match b {
                        dw_doc::Block::Sheet(s) if s.id == sheet_id && s.rows.len() > 1 => {
                            Some(s.rows.len() + 1)
                        }
                        _ => None,
                    })
                })
            });

        if let Some(row) = row_to_delete {
            self.delete_row(sheet_id, row);
        } else {
            self.show_toast("Bảng cần giữ tối thiểu 1 dòng dữ liệu.", true);
        }
    }

    pub fn delete_column(&self, sheet_id: &str, col_0based: usize) {
        let source = self.doc_source.get().clone();
        match delete_sheet_column(&source, sheet_id, col_0based) {
            Ok(updated) => {
                self.doc_editing_cell.set(None);
                self.commit_source_change(updated, true);
                self.show_toast(
                    format!("Đã xóa cột {} trong {sheet_id}.", col_to_letters(col_0based)),
                    false,
                );
            }
            Err(e) => self.show_toast(format!("Không xóa được cột: {e}"), true),
        }
    }

    pub fn delete_selected_or_last_column(&self, sheet_id: &str) {
        let source = self.doc_source.get().clone();
        let col_to_delete = self
            .doc_editing_cell
            .get()
            .as_ref()
            .filter(|c| c.sheet_id == sheet_id)
            .map(|c| c.col)
            .or_else(|| {
                dw_doc::parse(&source).ok().and_then(|doc| {
                    doc.blocks.iter().find_map(|b| match b {
                        dw_doc::Block::Sheet(s) if s.id == sheet_id && s.col_count() > 1 => {
                            Some(s.col_count() - 1)
                        }
                        _ => None,
                    })
                })
            });

        if let Some(col) = col_to_delete {
            self.delete_column(sheet_id, col);
        } else {
            self.show_toast("Bảng cần giữ tối thiểu 1 cột.", true);
        }
    }

    pub fn set_column_format(&self, sheet_id: &str, col_0based: usize, format_spec: Option<&str>) {
        let source = self.doc_source.get().clone();
        match set_sheet_column_format(&source, sheet_id, col_0based, format_spec) {
            Ok(updated) => {
                self.commit_source_change(updated, true);
                let col_letter = col_to_letters(col_0based);
                let desc = format_spec.unwrap_or("Tự động");
                self.show_toast(
                    format!("Đã đặt định dạng cột {col_letter} → {desc}."),
                    false,
                );
            }
            Err(e) => self.show_toast(format!("Không đổi được định dạng cột: {e}"), true),
        }
    }

    // --- Block-level Office Authoring ---

    pub fn select_block(&self, block_index: Option<usize>) {
        self.doc_selected_block.set(block_index);
        self.sync_active_tab_from_signals();
    }

    pub fn start_block_edit(&self, block_index: usize, label: String, raw_source: String) {
        self.doc_editing_cell.set(None);
        self.doc_selected_block.set(Some(block_index));
        self.doc_editing_block.set(Some(ActiveBlockEdit {
            block_index,
            label,
        }));
        self.doc_block_draft.set(raw_source);
        self.block_editor_focus.focus();
    }

    pub fn edit_selected_block(&self) {
        let Some(target_idx) = *self.doc_selected_block.get() else {
            self.show_toast("Hãy bấm chọn một khối trong tài liệu trước khi sửa.", true);
            return;
        };
        let found = {
            let blocks = self.doc_blocks.get();
            (0..blocks.len())
                .filter_map(|i| blocks.get(i))
                .find(|b| b.block_index() == target_idx)
                .map(|b| (b.edit_label(), b.raw_source().to_owned()))
        };
        if let Some((label, raw)) = found {
            self.start_block_edit(target_idx, label, raw);
        }
    }

    pub fn apply_block_edit(&self) {
        let Some(target) = self.doc_editing_block.get().clone() else {
            return;
        };
        let draft = self.doc_block_draft.get().clone();
        let source = self.doc_source.get().clone();
        match replace_block_source(&source, target.block_index, &draft) {
            Ok(updated) => {
                self.doc_editing_block.set(None);
                self.commit_source_change(updated, true);
            }
            Err(e) => self.show_toast(format!("Không cập nhật được khối: {e}"), true),
        }
    }

    pub fn cancel_block_edit(&self) {
        self.doc_editing_block.set(None);
        self.doc_block_draft.set(String::new());
    }

    pub fn insert_block(&self, kind: InsertBlockKind) {
        let source = self.doc_source.get().clone();
        let snippet = kind.snippet_for(&source);
        let after = *self.doc_selected_block.get();
        match insert_block_after(&source, after, &snippet) {
            Ok(updated) => {
                let inserted_idx = after.map(|i| i + 1).or_else(|| {
                    dw_doc::parse(&updated)
                        .ok()
                        .and_then(|d| d.blocks.len().checked_sub(1))
                });
                self.doc_selected_block.set(inserted_idx);
                self.commit_source_change(updated, true);
                if matches!(kind, InsertBlockKind::Slide) {
                    let slide_count = self.doc_slides.get().len();
                    if slide_count > 0 {
                        self.doc_active_slide.set(slide_count - 1);
                    }
                }
            }
            Err(e) => self.show_toast(format!("Không chèn được khối: {e}"), true),
        }
    }

    pub fn move_block_by(&self, block_index: usize, delta: isize) {
        let source = self.doc_source.get().clone();
        match move_block(&source, block_index, delta) {
            Ok(updated) if updated != source => {
                let new_idx = (block_index as isize + delta).max(0) as usize;
                self.doc_selected_block.set(Some(new_idx));
                self.commit_source_change(updated, true);
            }
            Ok(_) => {}
            Err(e) => self.show_toast(format!("Không di chuyển được khối: {e}"), true),
        }
    }

    pub fn delete_block_at(&self, block_index: usize) {
        let source = self.doc_source.get().clone();
        match delete_block(&source, block_index) {
            Ok(updated) => {
                if self
                    .doc_editing_block
                    .get()
                    .as_ref()
                    .is_some_and(|e| e.block_index == block_index)
                {
                    self.doc_editing_block.set(None);
                }
                self.doc_selected_block.set(None);
                self.commit_source_change(updated, true);
            }
            Err(e) => self.show_toast(format!("Không xóa được khối: {e}"), true),
        }
    }

    pub fn rename_document_title(&self, new_title: &str) {
        let source = self.doc_source.get().clone();
        let updated = update_frontmatter_title(&source, new_title);
        self.commit_source_change(updated, true);
    }

    pub fn select_outline_item(&self, item: &OutlineItem) {
        self.doc_selected_block.set(Some(item.block_index));
        if let Some(slide_idx) = item.slide_index {
            self.doc_active_slide.set(slide_idx);
        }
    }

    // --- Presentation & Slide Navigation ---

    pub fn step_slide(&self, delta: isize) {
        let len = self.doc_slides.get().len();
        if len == 0 {
            self.doc_active_slide.set(0);
            return;
        }
        let cur = *self.doc_active_slide.get() as isize;
        let next = (cur + delta).clamp(0, len as isize - 1) as usize;
        self.doc_active_slide.set(next);
        self.sync_active_tab_from_signals();
    }

    pub fn go_to_slide(&self, idx: usize) {
        let len = self.doc_slides.get().len();
        if len == 0 {
            self.doc_active_slide.set(0);
        } else {
            self.doc_active_slide.set(idx.min(len - 1));
        }
        self.sync_active_tab_from_signals();
    }

    pub fn go_to_last_slide(&self) {
        let len = self.doc_slides.get().len();
        if len > 0 {
            self.go_to_slide(len - 1);
        }
    }

    pub fn enter_slide_fullscreen(&self) {
        self.doc_view_mode.set(DocViewMode::Slides);
        self.slide_presentation_fullscreen.set(true);
        self.sync_active_tab_from_signals();
    }

    pub fn exit_slide_fullscreen(&self) {
        self.slide_presentation_fullscreen.set(false);
    }

    pub fn toggle_slide_fullscreen(&self) {
        if *self.slide_presentation_fullscreen.get() {
            self.exit_slide_fullscreen();
        } else {
            self.enter_slide_fullscreen();
        }
    }

    pub fn handle_slide_escape(&self) {
        if *self.slide_presentation_fullscreen.get() {
            self.exit_slide_fullscreen();
        } else if *self.doc_view_mode.get() == DocViewMode::Slides {
            self.doc_view_mode.set(DocViewMode::Document);
            self.sync_active_tab_from_signals();
        }
    }

    // --- Persistence, Storage Policy & Office Clipboard Interop ---

    pub fn set_storage_policy(&self, policy: StoragePolicy) {
        self.doc_storage_policy.set(policy);
        self.sync_active_tab_from_signals();
    }

    pub fn cycle_storage_policy(&self) {
        let next = match *self.doc_storage_policy.get() {
            StoragePolicy::Auto { .. } => StoragePolicy::PlainText,
            StoragePolicy::PlainText => StoragePolicy::AlwaysCompressed,
            StoragePolicy::AlwaysCompressed => StoragePolicy::default(),
        };
        self.set_storage_policy(next);
    }

    pub fn save_current(&self) {
        if let Some(path) = self.doc_path.get().clone() {
            self.save_to_path(path);
        } else {
            self.pick_save_file();
        }
    }

    pub fn save_to_path(&self, path: String) {
        self.sync_active_tab_from_signals();
        let active_id = *self.active_tab_id.get();
        let container = {
            let tabs = self.tabs.borrow();
            let Some(tab) = tabs.iter().find(|t| t.id == active_id) else {
                return;
            };
            DemenContainer {
                source: self.doc_source.get().clone(),
                assets: tab.assets.clone(),
                mode: *self.doc_storage_mode.get(),
            }
        };
        let requested_policy = *self.doc_storage_policy.get();
        let effective_policy =
            if !container.assets.is_empty() && matches!(requested_policy, StoragePolicy::PlainText) {
                StoragePolicy::AlwaysCompressed
            } else {
                requested_policy
            };

        match document_engine::save_demen_file(Path::new(&path), &container, effective_policy) {
            Ok(saved_mode) => {
                self.doc_path.set(Some(path.clone()));
                self.doc_storage_mode.set(saved_mode);
                self.doc_dirty.set(false);
                self.sync_active_tab_from_signals();
                self.rebuild_tabs_model();
                let recent_list = recent::record_recent_path(Path::new(&path));
                self.recent_paths.set(ModelRc::new(VecModel::from(recent_list)));
                let mode_label = match saved_mode {
                    StorageMode::PlainText => "UTF-8 thuần".to_owned(),
                    StorageMode::CompressedZip => format!("ZIP nén · {} ảnh", container.assets.len()),
                };
                self.show_toast(format!("Đã lưu {path} ({mode_label})."), false);
            }
            Err(e) => self.show_toast(format!("Lỗi lưu tệp: {e}"), true),
        }
    }

    pub fn cycle_export_format(&self) {
        let next = match *self.doc_export_format.get() {
            DemenExportFormat::PdfDoc => DemenExportFormat::PdfSlides,
            DemenExportFormat::PdfSlides => DemenExportFormat::HtmlDoc,
            DemenExportFormat::HtmlDoc => DemenExportFormat::HtmlSlides,
            DemenExportFormat::HtmlSlides => DemenExportFormat::Docx,
            DemenExportFormat::Docx => DemenExportFormat::Xlsx,
            DemenExportFormat::Xlsx => DemenExportFormat::Pptx,
            DemenExportFormat::Pptx => DemenExportFormat::PdfDoc,
        };
        self.doc_export_format.set(next);
    }

    pub fn export_to_path(&self, format: DemenExportFormat, out_path: String) {
        let source = self.doc_source.get().clone();
        let assets = self.active_tab_assets();
        match document_engine::export_demen_to_path(
            &source,
            &assets,
            format,
            Path::new(&out_path),
            self.is_dark(),
        ) {
            Ok(saved) => self.show_toast(format!("Đã xuất {}: {saved}", format.label()), false),
            Err(e) => self.show_toast(format!("Lỗi xuất tệp: {e}"), true),
        }
    }

    pub fn paste_clipboard_text(&self, pasted: &str) -> bool {
        let source = self.doc_source.get().clone();
        let assets = self.active_tab_assets();
        let sheet_id = self.next_pasted_sheet_id(&source);
        match document_engine::smart_paste_append(
            &source,
            &assets,
            pasted,
            &sheet_id,
            self.is_dark(),
        ) {
            Ok((updated, snapshot)) => {
                self.push_undo_snapshot(source);
                self.doc_source.set(updated);
                self.doc_dirty.set(true);
                self.apply_snapshot(snapshot);
                self.update_search_matches();
                self.sync_active_tab_from_signals();
                self.rebuild_tabs_model();
                self.show_toast("Đã dán và chuyển đổi dữ liệu từ Clipboard vào .demen.", false);
                true
            }
            Err(e) => {
                self.show_toast(e, true);
                false
            }
        }
    }

    pub fn apply_smart_paste(&self) {
        let pasted = self.doc_paste_input.get().clone();
        if self.paste_clipboard_text(&pasted) {
            self.doc_paste_input.set(String::new());
        }
    }

    pub fn extract_sheet_tsv(&self, sheet_id: &str, include_formulas: bool) -> Option<String> {
        let source = self.doc_source.get().clone();
        match document_engine::copy_sheet_as_tsv(&source, sheet_id, include_formulas) {
            Ok(tsv) => {
                self.doc_copy_tsv_output.set(tsv.clone());
                Some(tsv)
            }
            Err(e) => {
                self.show_toast(e, true);
                None
            }
        }
    }

    pub fn copy_sheet_tsv(&self, sheet_id: String, include_formulas: bool) {
        if self.extract_sheet_tsv(&sheet_id, include_formulas).is_some() {
            self.show_interop_drawer.set(true);
            self.show_toast(
                format!("Đã trích xuất TSV cho bảng `{sheet_id}` (sẵn sàng dán sang Excel)."),
                false,
            );
        }
    }

    fn next_pasted_sheet_id(&self, source: &str) -> String {
        let mut idx = 1usize;
        loop {
            let candidate = format!("tbl:paste-{idx}");
            if !source.contains(&candidate) {
                return candidate;
            }
            idx += 1;
        }
    }

    // --- Native Dialogs & Message Dispatch ---

    pub fn pick_open_file(&self) {
        if let Some(bridge) = &self.bridge {
            bridge.spawn_dialog(|| {
                let picked = pollster::block_on(
                    rfd::AsyncFileDialog::new()
                        .set_title("Mở tài liệu .demen")
                        .add_filter("Tài liệu Demen / Markdown", &["demen", "md"])
                        .pick_file(),
                )
                .map(|h| h.path().to_string_lossy().into_owned());
                UiMsg::PickedOpen(picked)
            });
        }
    }

    pub fn pick_save_file(&self) {
        if let Some(bridge) = &self.bridge {
            let suggested = self
                .doc_path
                .get()
                .as_ref()
                .and_then(|p| Path::new(p).file_name())
                .and_then(|n| n.to_str())
                .map(str::to_owned)
                .unwrap_or_else(|| "tai-lieu.demen".to_owned());
            bridge.spawn_dialog(move || {
                let picked = pollster::block_on(
                    rfd::AsyncFileDialog::new()
                        .set_title("Lưu tài liệu .demen")
                        .set_file_name(suggested)
                        .add_filter("Tài liệu Demen", &["demen"])
                        .save_file(),
                )
                .map(|h| h.path().to_string_lossy().into_owned());
                UiMsg::PickedSave(picked)
            });
        }
    }

    pub fn pick_import_file(&self) {
        if let Some(bridge) = &self.bridge {
            bridge.spawn_dialog(|| {
                let picked = pollster::block_on(
                    rfd::AsyncFileDialog::new()
                        .set_title("Nhập từ Excel, Word, PowerPoint hoặc CSV")
                        .add_filter(
                            "Office & Bảng dữ liệu",
                            &["xlsx", "docx", "pptx", "csv", "tsv", "demen"],
                        )
                        .pick_file(),
                )
                .map(|h| h.path().to_string_lossy().into_owned());
                UiMsg::PickedImport(picked)
            });
        }
    }

    pub fn pick_insert_image(&self) {
        if let Some(bridge) = &self.bridge {
            bridge.spawn_dialog(|| {
                let picked = pollster::block_on(
                    rfd::AsyncFileDialog::new()
                        .set_title("Chèn ảnh vào tài liệu .demen (đóng gói ZIP)")
                        .add_filter("Hình ảnh", &["png", "jpg", "jpeg", "webp", "svg"])
                        .pick_file(),
                )
                .map(|h| h.path().to_string_lossy().into_owned());
                UiMsg::PickedImage(picked)
            });
        }
    }

    pub fn pick_export_file(&self) {
        if let Some(bridge) = &self.bridge {
            let fmt = *self.doc_export_format.get();
            let ext = fmt.extension();
            let stem = self
                .doc_path
                .get()
                .as_ref()
                .and_then(|p| Path::new(p).file_stem())
                .and_then(|s| s.to_str())
                .map(str::to_owned)
                .unwrap_or_else(|| "tai-lieu-demen".to_owned());
            bridge.spawn_dialog(move || {
                let picked = pollster::block_on(
                    rfd::AsyncFileDialog::new()
                        .set_title(format!("Xuất sang {}", fmt.label()))
                        .set_file_name(format!("{stem}.{ext}"))
                        .add_filter(fmt.label(), &[ext])
                        .save_file(),
                )
                .map(|h| h.path().to_string_lossy().into_owned());
                UiMsg::PickedExport(fmt, picked)
            });
        }
    }

    pub fn apply(&self, msg: UiMsg) {
        match msg {
            UiMsg::PickedOpen(Some(path)) | UiMsg::PickedImport(Some(path)) => {
                self.open_file_in_tab(path);
            }
            UiMsg::PickedImage(Some(path)) => self.insert_image_from_path(&path),
            UiMsg::PickedSave(Some(path)) => self.save_to_path(path),
            UiMsg::PickedExport(fmt, Some(path)) => self.export_to_path(fmt, path),
            UiMsg::PickedOpen(None)
            | UiMsg::PickedSave(None)
            | UiMsg::PickedImport(None)
            | UiMsg::PickedImage(None)
            | UiMsg::PickedExport(_, None) => {}
            UiMsg::Toast { message, is_error } => self.show_toast(message, is_error),
        }
    }

    // --- Render / Evaluate Core ---

    pub fn refresh_render_only(&self) {
        let source = self.doc_source.get().clone();
        let assets = self.active_tab_assets();
        match document_engine::evaluate_and_render(&source, &assets, self.is_dark()) {
            Ok(snapshot) => self.apply_snapshot(snapshot),
            Err(err) => {
                self.doc_diagnostics
                    .set(ModelRc::new(VecModel::from(vec![err])));
            }
        }
    }

    fn apply_snapshot(&self, snapshot: DocumentSnapshot) {
        self.doc_title.set(snapshot.title);

        let blocks: Vec<UiDocBlock> = snapshot
            .blocks
            .into_iter()
            .map(|b| match b {
                RenderedBlock::Heading {
                    block_index,
                    raw_source,
                    level,
                    text,
                    slide_marker,
                } => UiDocBlock::Heading {
                    block_index,
                    raw_source,
                    level,
                    text,
                    slide_marker,
                },
                RenderedBlock::Paragraph {
                    block_index,
                    raw_source,
                    text,
                } => UiDocBlock::Paragraph {
                    block_index,
                    raw_source,
                    text,
                },
                RenderedBlock::Sheet {
                    block_index,
                    raw_source,
                    id,
                    title,
                    headers,
                    rows,
                } => UiDocBlock::Sheet {
                    block_index,
                    raw_source,
                    id,
                    title,
                    headers,
                    rows,
                },
                RenderedBlock::Visual {
                    block_index,
                    raw_source,
                    id,
                    kind,
                    title,
                    svg,
                    width,
                    height,
                    error,
                } => {
                    let (bitmap, render_err) = if error.is_some() || svg.is_empty() {
                        (None, error)
                    } else {
                        match rasterize_svg_to_bgra(&svg, 1.5) {
                            Ok((w, h, bgra)) => (Bitmap::from_bgra(w, h, bgra), None),
                            Err(e) => (None, Some(e.to_string())),
                        }
                    };
                    UiDocBlock::Visual {
                        block_index,
                        raw_source,
                        id,
                        kind,
                        title,
                        bitmap,
                        width,
                        height,
                        error: render_err,
                    }
                }
                RenderedBlock::Code {
                    block_index,
                    raw_source,
                    lang,
                    body,
                } => UiDocBlock::Code {
                    block_index,
                    raw_source,
                    lang,
                    body,
                },
                RenderedBlock::SlideRef {
                    block_index,
                    raw_source,
                    slide_index,
                    title,
                    layout,
                } => UiDocBlock::SlideRef {
                    block_index,
                    raw_source,
                    slide_index,
                    title,
                    layout,
                },
                RenderedBlock::ThematicBreak {
                    block_index,
                    raw_source,
                } => UiDocBlock::ThematicBreak {
                    block_index,
                    raw_source,
                },
            })
            .collect();

        let slides: Vec<UiSlideItem> = snapshot
            .slides
            .into_iter()
            .map(|s| {
                // Render 16:9 slides at 1.6x (1536x864) so fullscreen cinema stage stays sharp
                let bmp = rasterize_svg_to_bgra(&s.svg, 1.6)
                    .ok()
                    .and_then(|(w, h, bgra)| Bitmap::from_bgra(w, h, bgra));
                UiSlideItem {
                    index: s.index,
                    id: s.id,
                    title: s.title,
                    layout: s.layout,
                    notes: s.notes,
                    bitmap: bmp,
                    width: s.width,
                    height: s.height,
                }
            })
            .collect();

        let slide_len = slides.len();
        if slide_len == 0 {
            self.doc_active_slide.set(0);
        } else if *self.doc_active_slide.get() >= slide_len {
            self.doc_active_slide.set(slide_len - 1);
        }

        let diags: Vec<String> = snapshot
            .diagnostics
            .into_iter()
            .map(|d| d.message)
            .collect();

        let word_count = self.doc_source.get().split_whitespace().count();
        let asset_count = self.active_tab_assets().len();
        self.doc_asset_count.set(asset_count);
        let asset_seg = if asset_count > 0 {
            format!(" · {asset_count} ảnh")
        } else {
            String::new()
        };
        self.doc_stats_line.set(format!(
            "{} khối · {} bảng · {} slide{asset_seg} · ~{} từ",
            snapshot.block_count, snapshot.sheet_count, snapshot.slide_count, word_count
        ));

        self.doc_blocks.set(ModelRc::new(VecModel::from(blocks)));
        self.doc_outline
            .set(ModelRc::new(VecModel::from(snapshot.outline)));
        self.doc_slides.set(ModelRc::new(VecModel::from(slides)));
        self.doc_diagnostics
            .set(ModelRc::new(VecModel::from(diags)));
    }
}

fn is_image_ext(lower: &str) -> bool {
    lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
        || lower.ends_with(".svg")
}

fn find_next_case_insensitive(haystack: &str, needle: &str) -> Option<(usize, usize)> {
    let needle_chars: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    if needle_chars.is_empty() {
        return None;
    }

    for (start_byte, _) in haystack.char_indices() {
        let mut h_bytes = start_byte;
        let mut matched = true;
        for &n_ch in &needle_chars {
            let mut sub = haystack[h_bytes..].char_indices();
            let Some((_, h_ch)) = sub.next() else {
                matched = false;
                break;
            };
            let next_byte = h_bytes + h_ch.len_utf8();
            let mut lower_iter = h_ch.to_lowercase();
            let first = lower_iter.next();
            if first != Some(n_ch) || lower_iter.next().is_some() {
                matched = false;
                break;
            }
            h_bytes = next_byte;
        }
        if matched {
            return Some((start_byte, h_bytes));
        }
    }
    None
}

fn count_case_insensitive(haystack: &str, needle: &str) -> usize {
    let mut offset = 0usize;
    let mut count = 0usize;
    while offset < haystack.len() {
        let Some((s, e)) = find_next_case_insensitive(&haystack[offset..], needle) else {
            break;
        };
        count += 1;
        offset += e.max(s + 1);
    }
    count
}

fn replace_all_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> (String, usize) {
    let mut out = String::with_capacity(haystack.len());
    let mut offset = 0usize;
    let mut count = 0usize;
    while offset < haystack.len() {
        let Some((s, e)) = find_next_case_insensitive(&haystack[offset..], needle) else {
            break;
        };
        out.push_str(&haystack[offset..offset + s]);
        out.push_str(replacement);
        count += 1;
        offset += e.max(s + 1);
    }
    if count == 0 {
        return (haystack.to_owned(), 0);
    }
    out.push_str(&haystack[offset..]);
    (out, count)
}
