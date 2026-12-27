//! `.demen` living-document core crate.
//!
//! Provides a lossless source-span AST parser, reactive spreadsheet/formula evaluator (DAG),
//! surgical cell editing, and transparent Plain-UTF8 / Compressed-ZIP `.demen` storage.
#![forbid(unsafe_code)]

pub mod ast;
pub mod calc;
pub mod edit;
pub mod format;
pub mod interop;
pub mod parser;
pub mod render;
pub mod slides;
pub mod storage;

use std::path::Path;

pub use ast::{
    Block, ChartBlock, DemenDocument, DiagramBlock, Frontmatter, Inline, MathSyntax, ParamValue,
    PlotBlock, RefKind, ReferencesBlock, SheetBlock, SheetCell, SlideBlock, Span,
};
pub use calc::{
    CalcError, CellVal, CitationEntry, Diagnostic, DiagnosticKind, EvaluatedDocument,
    EvaluatedExpr, EvaluatedSheet, RefTarget, evaluate,
};
pub use edit::{
    add_sheet_column, add_sheet_row, delete_block, delete_sheet_column, delete_sheet_row,
    edit_sheet_cell, insert_block_after, insert_sheet_row_at, move_block, replace_block_source,
    set_sheet_column_format, update_frontmatter_title,
};
pub use format::{FormatSpec, format_value};
pub use interop::{
    DemenExportFormat,
    clipboard::{sheet_to_html_table, sheet_to_tsv, smart_paste_to_demen},
    export_document, export_document_to_path, export_document_to_path_with_assets,
    export_document_with_assets,
    import::{
        import_csv_to_demen, import_docx_bytes_to_container, import_docx_bytes_to_demen,
        import_file_to_container, import_file_to_demen, import_pptx_bytes_to_container,
        import_pptx_bytes_to_demen, import_xlsx_bytes_to_demen,
    },
    prose::format_inline_math_unicode,
};
pub use parser::{normalize_id, parse};
pub use render::{
    RenderTheme, RenderedVisual, chart::render_chart, diagram::render_diagram, encode_bgra_to_png,
    encode_png_icns, encode_png_ico, latex::latex_to_typst, math::render_math,
    normalize_asset_to_png, plot::render_plot, rasterize_svg_to_bgra, rasterize_svg_to_png,
    rasterize_svg_to_png_300dpi,
};
pub use slides::{
    ProjectedSlide, project_slides, render_slide_svg, render_slide_svg_with_assets,
    resolve_inline_text,
};
pub use storage::{
    DEFAULT_COMPRESS_THRESHOLD, DemenContainer, StorageMode, StoragePolicy, add_asset,
    encode_base64, mime_for_asset_path, open_file, prune_unused_assets, read_bytes, save_file,
    write_bytes,
};

#[derive(Debug, thiserror::Error)]
pub enum DocError {
    #[error("parse error at byte {offset}: {message}")]
    Parse { offset: usize, message: String },
    #[error("sheet `{0}` not found")]
    SheetNotFound(String),
    #[error("block index {0} not found")]
    BlockNotFound(usize),
    #[error("cell ({row}, {col}) not found in sheet `{sheet_id}`")]
    CellNotFound {
        sheet_id: String,
        row: usize,
        col: usize,
    },
    #[error(
        "binary assets require compressed container mode (cannot save with StoragePolicy::PlainText)"
    )]
    AssetsRequireContainer,
    #[error("invalid .demen container: {0}")]
    InvalidContainer(String),
    #[error("render error: {0}")]
    Render(String),
    #[error("i/o error at {path}: {source}")]
    Io {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    #[error("zip error: {0}")]
    Zip(String),
}

/// Evaluates raw `.demen` source text directly into an [`EvaluatedDocument`].
pub fn parse_and_evaluate(source: &str) -> Result<EvaluatedDocument, DocError> {
    let doc = parse(source)?;
    Ok(evaluate(&doc))
}

/// Opens a `.demen` file from disk, parses it, and evaluates all live formulas and references.
pub fn open_and_evaluate(path: &Path) -> Result<(DemenContainer, EvaluatedDocument), DocError> {
    let container = open_file(path)?;
    let evaluated = parse_and_evaluate(&container.source)?;
    Ok((container, evaluated))
}
