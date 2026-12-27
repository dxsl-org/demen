//! Reactive state, multi-tab workspace, undo/redo, ZIP image assets,
//! fullscreen slide presentation, search/replace, and `.demen` office actions.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::rc::Rc;

use dw_doc::{
    DemenContainer, DemenExportFormat, StorageMode, StoragePolicy, add_asset, add_sheet_column,
    add_sheet_row, calc::col_to_letters, delete_block, delete_sheet_column, delete_sheet_row,
    encode_bgra_to_png, insert_block_after, insert_sheet_row_at, move_block, prune_unused_assets,
    replace_block_source, set_sheet_column_format, update_frontmatter_title,
};
use lipos::CloseHandle;
use lipos::model::{ModelRc, VecModel};
use lipos::prelude::{Bitmap, FocusHandle, Signal};
use lipos::theme::SystemPalette;

use crate::document_engine::{self, DocumentSnapshot, OutlineItem, RenderedBlock, SheetCellView};
use crate::recent::{self, UiPreferences};
use crate::runtime::{DialogBridge, UiMsg};
use crate::templates::{DocTemplate, InsertBlockKind};
use crate::theme::AppearancePreset;
use crate::views::scroll::BlockAnchors;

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

    pub fn to_index(self) -> i32 {
        match self {
            DocViewMode::Document => 0,
            DocViewMode::Split => 1,
            DocViewMode::Source => 2,
            DocViewMode::Slides => 3,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => DocViewMode::Split,
            2 => DocViewMode::Source,
            3 => DocViewMode::Slides,
            _ => DocViewMode::Document,
        }
    }
}

/// Snapshot stored on undo/redo stacks so source text, embedded ZIP assets, and storage mode
/// revert and restore atomically.
#[derive(Clone)]
pub struct UndoSnapshot {
    pub source: String,
    pub assets: BTreeMap<String, Vec<u8>>,
    pub storage_mode: StorageMode,
}

/// A single case-insensitive match `(start_byte, end_byte, containing_block_index)`.
pub type SearchMatch = (usize, usize, Option<usize>);

/// Pending unsaved-changes confirmation modal state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingConfirm {
    CloseTab { tab_id: u64, title: String },
    QuitApp { dirty_count: usize },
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
    pub undo_stack: Vec<UndoSnapshot>,
    pub redo_stack: Vec<UndoSnapshot>,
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
    References {
        block_index: usize,
        raw_source: String,
        title: String,
        items: Vec<String>,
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
            | UiDocBlock::References { block_index, .. }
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
            | UiDocBlock::References { raw_source, .. }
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
            UiDocBlock::References { title, .. } => title.clone(),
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
    pub close_handle: Rc<RefCell<Option<CloseHandle>>>,
    pub appearance: Signal<AppearancePreset>,
    pub system_palette: Signal<SystemPalette>,
    pub toast_message: Signal<String>,
    pub toast_is_error: Signal<bool>,
    pub toast_timer_running: Signal<bool>,
    pub pending_confirm: Signal<Option<PendingConfirm>>,
    pub pending_close_after_save: Rc<RefCell<Option<u64>>>,

    // Focus handles for instant keyboard ergonomics
    pub formula_focus: FocusHandle,
    pub block_editor_focus: FocusHandle,
    pub search_focus: FocusHandle,
    pub command_palette_focus: FocusHandle,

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
    pub view_mode_index: Signal<i32>,
    pub doc_blocks: Signal<ModelRc<UiDocBlock>>,
    pub doc_outline: Signal<ModelRc<OutlineItem>>,
    pub doc_frontmatter_bib: Signal<ModelRc<String>>,
    pub doc_diagnostics: Signal<ModelRc<String>>,
    pub doc_slides: Signal<ModelRc<UiSlideItem>>,
    pub doc_active_slide: Signal<usize>,
    pub doc_selected_block: Signal<Option<usize>>,
    pub doc_stats_line: Signal<String>,
    pub doc_asset_bitmaps: Rc<RefCell<HashMap<String, Bitmap>>>,
    pub doc_asset_count: Signal<usize>,
    pub slide_presentation_fullscreen: Signal<bool>,
    pub doc_block_anchors: BlockAnchors,
    pub doc_scroll_to_block: Signal<Option<(usize, u64)>>,
    pub doc_scroll_nonce: Rc<Cell<u64>>,
    pub doc_scroll_offset: Rc<Cell<f32>>,

    // Contextual editors, command palette & drawers
    pub doc_editing_cell: Signal<Option<ActiveCellEdit>>,
    pub doc_cell_formula: Signal<String>,
    pub doc_editing_block: Signal<Option<ActiveBlockEdit>>,
    pub doc_block_draft: Signal<String>,
    pub doc_show_notes: Signal<bool>,
    pub show_outline: Signal<bool>,
    pub show_recent_drawer: Signal<bool>,
    pub show_interop_drawer: Signal<bool>,
    pub show_command_palette: Signal<bool>,
    pub command_palette_query: Signal<String>,
    pub show_search_bar: Signal<bool>,
    pub search_query: Signal<String>,
    pub replace_query: Signal<String>,
    pub search_match_count: Signal<usize>,
    pub search_matches: Rc<RefCell<Vec<SearchMatch>>>,
    pub search_active_index: Signal<usize>,
    pub search_status_label: Signal<String>,
    pub recent_paths: Signal<ModelRc<String>>,
    pub doc_paste_input: Signal<String>,
    pub doc_copy_tsv_output: Signal<String>,
    pub doc_export_format: Signal<DemenExportFormat>,
    pub export_format_label: Signal<String>,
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
            close_handle: Rc::new(RefCell::new(None)),
            appearance: Signal::new(AppearancePreset::CellosLight),
            system_palette: Signal::new(SystemPalette::Light),
            toast_message: Signal::new(String::new()),
            toast_is_error: Signal::new(false),
            toast_timer_running: Signal::new(false),
            pending_confirm: Signal::new(None),
            pending_close_after_save: Rc::new(RefCell::new(None)),

            formula_focus: FocusHandle::new(),
            block_editor_focus: FocusHandle::new(),
            search_focus: FocusHandle::new(),
            command_palette_focus: FocusHandle::new(),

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
            view_mode_index: Signal::new(DocViewMode::Document.to_index()),
            doc_blocks: Signal::new(ModelRc::new(VecModel::default())),
            doc_outline: Signal::new(ModelRc::new(VecModel::default())),
            doc_frontmatter_bib: Signal::new(ModelRc::new(VecModel::default())),
            doc_diagnostics: Signal::new(ModelRc::new(VecModel::default())),
            doc_slides: Signal::new(ModelRc::new(VecModel::default())),
            doc_active_slide: Signal::new(0),
            doc_selected_block: Signal::new(None),
            doc_stats_line: Signal::new(String::new()),
            doc_asset_bitmaps: Rc::new(RefCell::new(HashMap::new())),
            doc_asset_count: Signal::new(0),
            slide_presentation_fullscreen: Signal::new(false),
            doc_block_anchors: Rc::new(RefCell::new(HashMap::new())),
            doc_scroll_to_block: Signal::new(None),
            doc_scroll_nonce: Rc::new(Cell::new(0)),
            doc_scroll_offset: Rc::new(Cell::new(0.0)),

            doc_editing_cell: Signal::new(None),
            doc_cell_formula: Signal::new(String::new()),
            doc_editing_block: Signal::new(None),
            doc_block_draft: Signal::new(String::new()),
            doc_show_notes: Signal::new(true),
            show_outline: Signal::new(true),
            show_recent_drawer: Signal::new(false),
            show_interop_drawer: Signal::new(false),
            show_command_palette: Signal::new(false),
            command_palette_query: Signal::new(String::new()),
            show_search_bar: Signal::new(false),
            search_query: Signal::new(String::new()),
            replace_query: Signal::new(String::new()),
            search_match_count: Signal::new(0),
            search_matches: Rc::new(RefCell::new(Vec::new())),
            search_active_index: Signal::new(0),
            search_status_label: Signal::new("0 khớp".to_owned()),
            recent_paths: Signal::new(ModelRc::new(VecModel::default())),
            doc_paste_input: Signal::new(String::new()),
            doc_copy_tsv_output: Signal::new(String::new()),
            doc_export_format: Signal::new(DemenExportFormat::default()),
            export_format_label: Signal::new(DemenExportFormat::default().label().to_owned()),
            can_undo: Signal::new(false),
            can_redo: Signal::new(false),
        };

        // Keep SegmentedControl index synced whenever `doc_view_mode` is set directly.
        {
            let vm = state.doc_view_mode.clone();
            let vmi = state.view_mode_index.clone();
            let sub = state.doc_view_mode.subscribe(move || {
                let target = vm.get().to_index();
                if *vmi.get() != target {
                    vmi.set(target);
                }
            });
            state.doc_view_mode.keep(sub);
        }

        // Keep export Dropdown label synced whenever `doc_export_format` changes.
        {
            let ef = state.doc_export_format.clone();
            let efl = state.export_format_label.clone();
            let sub = state.doc_export_format.subscribe(move || {
                let target = ef.get().label().to_owned();
                if *efl.get() != target {
                    efl.set(target);
                }
            });
            state.doc_export_format.keep(sub);
        }

        state.refresh_render_only();
        state.rebuild_tabs_model();
        state
    }

    pub fn attach_close_handle(&self, handle: CloseHandle) {
        *self.close_handle.borrow_mut() = Some(handle);
    }

    pub fn load_preferences(&self) {
        let prefs = recent::load_preferences();
        if let Some(preset) = AppearancePreset::from_key(&prefs.appearance) {
            self.appearance.set(preset);
        }
        self.show_outline.set(prefs.show_outline);
        self.refresh_render_only();
    }

    fn persist_preferences_if_live(&self) {
        if self.bridge.is_none() {
            return;
        }
        let prefs = UiPreferences {
            appearance: self.appearance.get().to_key().to_owned(),
            show_outline: *self.show_outline.get(),
        };
        recent::save_preferences(&prefs);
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
        self.persist_preferences_if_live();
    }

    pub fn cycle_appearance(&self) {
        let next = self.appearance.get().next();
        self.set_appearance(next);
    }

    pub fn toggle_outline(&self) {
        self.show_outline.update(|v| *v = !*v);
        self.persist_preferences_if_live();
    }

    pub fn set_view_mode(&self, mode: DocViewMode) {
        self.doc_view_mode.set(mode);
        self.view_mode_index.set(mode.to_index());
        self.sync_active_tab_from_signals();
    }

    pub fn set_view_mode_index(&self, idx: i32) {
        self.set_view_mode(DocViewMode::from_index(idx));
    }

    pub fn select_export_format_by_label(&self, label: &str) {
        if let Some(fmt) = DemenExportFormat::ALL
            .into_iter()
            .find(|f| f.label() == label)
        {
            self.doc_export_format.set(fmt);
            self.export_format_label.set(fmt.label().to_owned());
        }
    }

    pub fn open_command_palette(&self) {
        self.command_palette_query.set(String::new());
        self.show_command_palette.set(true);
        self.command_palette_focus.focus();
    }

    pub fn close_command_palette(&self) {
        self.show_command_palette.set(false);
        self.command_palette_query.set(String::new());
    }

    pub fn show_toast(&self, msg: impl Into<String>, is_error: bool) {
        self.toast_is_error.set(is_error);
        self.toast_message.set(msg.into());
        self.toast_timer_running.set(false);
        self.toast_timer_running.set(true);
    }

    pub fn clear_toast(&self) {
        self.toast_timer_running.set(false);
        self.toast_message.set(String::new());
        self.toast_is_error.set(false);
    }

    pub fn request_scroll_to_block(&self, block_index: usize) {
        let next = self.doc_scroll_nonce.get().wrapping_add(1).max(1);
        self.doc_scroll_nonce.set(next);
        self.doc_scroll_to_block.set(Some((block_index, next)));
    }

    pub fn scroll_offset(&self) -> f32 {
        self.doc_scroll_offset.get()
    }

    pub fn handle_global_escape(&self) {
        if self.pending_confirm.get().is_some() {
            self.cancel_confirm();
        } else if *self.show_command_palette.get() {
            self.close_command_palette();
        } else if self.doc_editing_cell.get().is_some() {
            self.doc_editing_cell.set(None);
        } else if self.doc_editing_block.get().is_some() {
            self.cancel_block_edit();
        } else if *self.show_search_bar.get() {
            self.show_search_bar.set(false);
        } else if *self.show_recent_drawer.get() {
            self.show_recent_drawer.set(false);
        } else if *self.show_interop_drawer.get() {
            self.show_interop_drawer.set(false);
        } else if *self.doc_view_mode.get() == DocViewMode::Slides {
            self.doc_view_mode.set(DocViewMode::Document);
            self.sync_active_tab_from_signals();
        } else if self.doc_selected_block.get().is_some() {
            self.select_block(None);
        }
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
        let found = self.tabs.borrow().iter().find(|t| t.id == tab_id).cloned();
        if let Some(tab) = found {
            self.load_tab_into_signals(&tab);
            self.refresh_render_only();
            self.rebuild_tabs_model();
        }
    }

    /// Requests closing `tab_id`: if the tab has unsaved changes, opens the confirmation modal;
    /// otherwise closes immediately.
    pub fn request_close_tab(&self, tab_id: u64) {
        self.sync_active_tab_from_signals();
        let dirty_title = self
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == tab_id && t.dirty)
            .map(|t| t.title.clone());
        if let Some(title) = dirty_title {
            self.pending_confirm
                .set(Some(PendingConfirm::CloseTab { tab_id, title }));
        } else {
            self.close_tab(tab_id);
        }
    }

    /// Requests exiting Demen: if any open tab has unsaved changes, opens the confirmation modal;
    /// otherwise closes the window immediately.
    pub fn request_quit_app(&self) {
        self.sync_active_tab_from_signals();
        let dirty_count = self.tabs.borrow().iter().filter(|t| t.dirty).count();
        if dirty_count > 0 {
            self.pending_confirm
                .set(Some(PendingConfirm::QuitApp { dirty_count }));
        } else if let Some(handle) = self.close_handle.borrow().as_ref() {
            handle.close();
        }
    }

    pub fn cancel_confirm(&self) {
        self.pending_confirm.set(None);
        *self.pending_close_after_save.borrow_mut() = None;
    }

    pub fn confirm_discard(&self) {
        let Some(action) = self.pending_confirm.get().clone() else {
            return;
        };
        self.pending_confirm.set(None);
        match action {
            PendingConfirm::CloseTab { tab_id, .. } => self.close_tab(tab_id),
            PendingConfirm::QuitApp { .. } => {
                if let Some(handle) = self.close_handle.borrow().as_ref() {
                    handle.close();
                }
            }
        }
    }

    pub fn confirm_save_and_close(&self) {
        let Some(action) = self.pending_confirm.get().clone() else {
            return;
        };
        self.pending_confirm.set(None);
        match action {
            PendingConfirm::CloseTab { tab_id, .. } => {
                if *self.active_tab_id.get() != tab_id {
                    self.switch_tab(tab_id);
                }
                if let Some(path) = self.doc_path.get().clone() {
                    self.save_to_path(path);
                    if !*self.doc_dirty.get() {
                        self.close_tab(tab_id);
                    }
                } else {
                    *self.pending_close_after_save.borrow_mut() = Some(tab_id);
                    self.pick_save_file();
                }
            }
            PendingConfirm::QuitApp { .. } => {
                if let Some(handle) = self.close_handle.borrow().as_ref() {
                    handle.close();
                }
            }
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
                    self.recent_paths
                        .set(ModelRc::new(VecModel::from(recent_list)));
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
                        storage_mode: container.mode,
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

        let prev_source = self.doc_source.get().clone();
        self.push_undo_snapshot(prev_source.clone());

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

        let after = *self.doc_selected_block.get();
        match insert_block_after(&prev_source, after, &snippet) {
            Ok(updated) => {
                let inserted_idx = after.map(|i| i + 1).or_else(|| {
                    dw_doc::parse(&updated)
                        .ok()
                        .and_then(|d| d.blocks.len().checked_sub(1))
                });
                self.doc_selected_block.set(inserted_idx);
                self.commit_source_change(updated, false);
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
            let snap = UndoSnapshot {
                source: previous_source,
                assets: tab.assets.clone(),
                storage_mode: tab.storage_mode,
            };
            if tab
                .undo_stack
                .last()
                .is_some_and(|s| s.source == snap.source && s.assets.len() == snap.assets.len())
            {
                return;
            }
            if tab.undo_stack.len() >= MAX_UNDO {
                tab.undo_stack.remove(0);
            }
            tab.undo_stack.push(snap);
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
                    let prev = UndoSnapshot {
                        source: tab.source.clone(),
                        assets: tab.assets.clone(),
                        storage_mode: tab.storage_mode,
                    };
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
            let cur = UndoSnapshot {
                source: self.doc_source.get().clone(),
                assets: tab.assets.clone(),
                storage_mode: *self.doc_storage_mode.get(),
            };
            tab.redo_stack.push(cur);
            tab.source = prev.source.clone();
            tab.assets = prev.assets.clone();
            tab.storage_mode = prev.storage_mode;
            tab.dirty = true;
            self.can_undo.set(!tab.undo_stack.is_empty());
            self.can_redo.set(true);
            prev
        };
        self.doc_editing_cell.set(None);
        self.doc_editing_block.set(None);
        self.doc_source.set(restored.source);
        self.doc_storage_mode.set(restored.storage_mode);
        self.doc_dirty.set(true);
        self.rebuild_asset_bitmap_cache();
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
            let cur = UndoSnapshot {
                source: self.doc_source.get().clone(),
                assets: tab.assets.clone(),
                storage_mode: *self.doc_storage_mode.get(),
            };
            tab.undo_stack.push(cur);
            tab.source = next.source.clone();
            tab.assets = next.assets.clone();
            tab.storage_mode = next.storage_mode;
            tab.dirty = true;
            self.can_undo.set(true);
            self.can_redo.set(!tab.redo_stack.is_empty());
            next
        };
        self.doc_editing_cell.set(None);
        self.doc_editing_block.set(None);
        self.doc_source.set(restored.source);
        self.doc_storage_mode.set(restored.storage_mode);
        self.doc_dirty.set(true);
        self.rebuild_asset_bitmap_cache();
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
            self.search_matches.borrow_mut().clear();
            self.search_match_count.set(0);
            self.search_active_index.set(0);
            self.search_status_label.set("0 khớp".to_owned());
            return;
        }
        let haystack = self.doc_source.get().clone();
        let spans: Vec<(usize, usize)> = dw_doc::parse(&haystack)
            .ok()
            .map(|d| {
                d.blocks
                    .iter()
                    .map(|b| (b.span().start, b.span().end))
                    .collect()
            })
            .unwrap_or_default();
        let hits = collect_matches_case_insensitive(&haystack, &needle, &spans);
        let count = hits.len();
        *self.search_matches.borrow_mut() = hits;
        self.search_match_count.set(count);
        if count == 0 {
            self.search_active_index.set(0);
            self.search_status_label.set("0 khớp".to_owned());
        } else {
            let cur = (*self.search_active_index.get()).min(count - 1);
            self.search_active_index.set(cur);
            self.search_status_label
                .set(format!("{} / {count} khớp", cur + 1));
        }
    }

    pub fn step_search_match(&self, delta: isize) {
        let len = self.search_matches.borrow().len();
        if len == 0 {
            self.update_search_matches();
            if self.search_matches.borrow().is_empty() {
                return;
            }
        }
        let len = self.search_matches.borrow().len();
        let cur = *self.search_active_index.get() as isize;
        let next = (cur + delta).rem_euclid(len as isize) as usize;
        self.search_active_index.set(next);
        self.search_status_label
            .set(format!("{} / {len} khớp", next + 1));
        if let Some(&(_, _, Some(block_idx))) = self.search_matches.borrow().get(next) {
            if *self.doc_view_mode.get() == DocViewMode::Slides {
                self.set_view_mode(DocViewMode::Document);
            }
            self.select_block(Some(block_idx));
            self.request_scroll_to_block(block_idx);
        }
    }

    pub fn replace_next(&self) {
        let needle = self.search_query.get().clone();
        if needle.is_empty() {
            return;
        }
        self.update_search_matches();
        let active = *self.search_active_index.get();
        let span_opt = {
            let matches = self.search_matches.borrow();
            matches.get(active).or_else(|| matches.first()).copied()
        };
        let Some((start, end, _)) = span_opt else {
            self.show_toast("Không tìm thấy chuỗi cần thay thế.", true);
            return;
        };
        let replacement = self.replace_query.get().clone();
        let haystack = self.doc_source.get().clone();
        if end > haystack.len() || start > end {
            return;
        }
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

    /// Applies current formula-bar edit and moves selection by `(d_row, d_col)` within the sheet.
    pub fn apply_cell_edit_and_move(&self, d_row: isize, d_col: isize) {
        if self.doc_editing_cell.get().is_none() {
            return;
        }
        self.apply_cell_edit();
        self.move_active_cell(d_row, d_col);
    }

    /// Moves active spreadsheet cell selection by `(d_row, d_col)` without editing.
    pub fn move_active_cell(&self, d_row: isize, d_col: isize) {
        let Some(target) = self.doc_editing_cell.get().clone() else {
            return;
        };
        let next_row = (target.row as isize + d_row).max(1) as usize;
        let next_col = (target.col as isize + d_col).max(0) as usize;
        let next_raw = {
            let blocks = self.doc_blocks.get();
            (0..blocks.len())
                .filter_map(|i| blocks.get(i))
                .find_map(|b| match b {
                    UiDocBlock::Sheet {
                        id, headers, rows, ..
                    } if id == target.sheet_id => {
                        if next_row == 1 {
                            headers.get(next_col).cloned()
                        } else {
                            rows.get(next_row - 2)
                                .and_then(|r| r.get(next_col))
                                .map(|c| c.raw.clone())
                        }
                    }
                    _ => None,
                })
        };
        if let Some(raw) = next_raw {
            self.select_cell(target.sheet_id, next_row, next_col, raw);
        }
    }

    /// Applies current formula-bar edit and moves selection down one row in the same column.
    pub fn apply_cell_edit_and_advance(&self) {
        self.apply_cell_edit_and_move(1, 0);
    }

    pub fn insert_row_at(&self, sheet_id: &str, row_1based: usize) {
        let source = self.doc_source.get().clone();
        match insert_sheet_row_at(&source, sheet_id, row_1based, None) {
            Ok(updated) => {
                self.commit_source_change(updated, true);
                self.show_toast(
                    format!("Đã chèn dòng mới tại vị trí {row_1based} trong {sheet_id}."),
                    false,
                );
            }
            Err(e) => self.show_toast(format!("Không chèn được dòng: {e}"), true),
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
                    format!(
                        "Đã xóa cột {} trong {sheet_id}.",
                        col_to_letters(col_0based)
                    ),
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
        self.doc_editing_block
            .set(Some(ActiveBlockEdit { block_index, label }));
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

    pub fn append_draft_snippet(&self, snippet: &str) {
        self.doc_block_draft.update(|draft| {
            if !draft.is_empty() && !draft.ends_with([' ', '\n']) && !snippet.starts_with('\n') {
                draft.push(' ');
            }
            draft.push_str(snippet);
        });
        self.block_editor_focus.focus();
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
        if *self.doc_view_mode.get() == DocViewMode::Slides {
            if let Some(slide_idx) = item.slide_index {
                self.doc_active_slide.set(slide_idx);
            } else {
                self.set_view_mode(DocViewMode::Document);
            }
        } else if let Some(slide_idx) = item.slide_index {
            self.doc_active_slide.set(slide_idx);
        }
        self.request_scroll_to_block(item.block_index);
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
        let source = self.doc_source.get().clone();
        let (container, pruned_count) = {
            let mut tabs = self.tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == active_id) else {
                return;
            };
            let pruned = prune_unused_assets(&source, &mut tab.assets);
            let container = DemenContainer {
                source: source.clone(),
                assets: tab.assets.clone(),
                mode: *self.doc_storage_mode.get(),
            };
            (container, pruned)
        };
        if pruned_count > 0 {
            self.rebuild_asset_bitmap_cache();
        }
        let requested_policy = *self.doc_storage_policy.get();
        let effective_policy = if !container.assets.is_empty()
            && matches!(requested_policy, StoragePolicy::PlainText)
        {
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
                self.recent_paths
                    .set(ModelRc::new(VecModel::from(recent_list)));
                let mode_label = match saved_mode {
                    StorageMode::PlainText => "UTF-8 thuần".to_owned(),
                    StorageMode::CompressedZip => {
                        format!("ZIP nén · {} ảnh", container.assets.len())
                    }
                };
                self.show_toast(format!("Đã lưu {path} ({mode_label})."), false);
                if let Some(close_id) = self.pending_close_after_save.borrow_mut().take() {
                    self.close_tab(close_id);
                }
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
                self.show_toast(
                    "Đã dán và chuyển đổi dữ liệu từ Clipboard vào .demen.",
                    false,
                );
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
        if self
            .extract_sheet_tsv(&sheet_id, include_formulas)
            .is_some()
        {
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
            let fut = rfd::AsyncFileDialog::new()
                .set_title("Mở tài liệu .demen")
                .add_filter("Tài liệu Demen / Markdown", &["demen", "md"])
                .pick_file();
            bridge.spawn_future(fut, |picked| {
                UiMsg::PickedOpen(picked.map(|h| h.path().to_string_lossy().into_owned()))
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
            let fut = rfd::AsyncFileDialog::new()
                .set_title("Lưu tài liệu .demen")
                .set_file_name(suggested)
                .add_filter("Tài liệu Demen", &["demen"])
                .save_file();
            bridge.spawn_future(fut, |picked| {
                UiMsg::PickedSave(picked.map(|h| h.path().to_string_lossy().into_owned()))
            });
        }
    }

    pub fn pick_import_file(&self) {
        if let Some(bridge) = &self.bridge {
            let fut = rfd::AsyncFileDialog::new()
                .set_title("Nhập từ Excel, Word, PowerPoint hoặc CSV")
                .add_filter(
                    "Office & Bảng dữ liệu",
                    &["xlsx", "docx", "pptx", "csv", "tsv", "demen"],
                )
                .pick_file();
            bridge.spawn_future(fut, |picked| {
                UiMsg::PickedImport(picked.map(|h| h.path().to_string_lossy().into_owned()))
            });
        }
    }

    pub fn pick_insert_image(&self) {
        if let Some(bridge) = &self.bridge {
            let fut = rfd::AsyncFileDialog::new()
                .set_title("Chèn ảnh vào tài liệu .demen (đóng gói ZIP)")
                .add_filter("Hình ảnh", &["png", "jpg", "jpeg", "webp", "svg"])
                .pick_file();
            bridge.spawn_future(fut, |picked| {
                UiMsg::PickedImage(picked.map(|h| h.path().to_string_lossy().into_owned()))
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
            let fut = rfd::AsyncFileDialog::new()
                .set_title(format!("Xuất sang {}", fmt.label()))
                .set_file_name(format!("{stem}.{ext}"))
                .add_filter(fmt.label(), &[ext])
                .save_file();
            bridge.spawn_future(fut, move |picked| {
                UiMsg::PickedExport(fmt, picked.map(|h| h.path().to_string_lossy().into_owned()))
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
                        match document_engine::cached_svg_bitmap(&svg, 2.0) {
                            Ok(bmp) => (Some(bmp), None),
                            Err(e) => (None, Some(e)),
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
                RenderedBlock::References {
                    block_index,
                    raw_source,
                    title,
                    items,
                } => UiDocBlock::References {
                    block_index,
                    raw_source,
                    title,
                    items,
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
                // Render 16:9 slides at 1.6x (1536x864) via bounded SVG cache
                let bmp = document_engine::cached_svg_bitmap(&s.svg, 1.6).ok();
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
        self.doc_frontmatter_bib.set(ModelRc::new(VecModel::from(
            snapshot.frontmatter_bibliography,
        )));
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

fn collect_matches_case_insensitive(
    haystack: &str,
    needle: &str,
    block_spans: &[(usize, usize)],
) -> Vec<SearchMatch> {
    let mut offset = 0usize;
    let mut hits = Vec::new();
    while offset < haystack.len() {
        let Some((s, e)) = find_next_case_insensitive(&haystack[offset..], needle) else {
            break;
        };
        let abs_start = offset + s;
        let abs_end = offset + e;
        let block_idx = block_spans
            .iter()
            .position(|&(bs, be)| abs_start >= bs && abs_start <= be);
        hits.push((abs_start, abs_end, block_idx));
        offset += e.max(s + 1);
    }
    hits
}

fn replace_all_case_insensitive(
    haystack: &str,
    needle: &str,
    replacement: &str,
) -> (String, usize) {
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
