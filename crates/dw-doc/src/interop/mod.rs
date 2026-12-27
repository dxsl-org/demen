//! Backward-compatibility interoperability bridge:
//! Smart Copy/Paste (Excel TSV / Word HTML), Office Import (`.csv`, `.xlsx`, `.docx`, `.pptx`),
//! and Multi-Format Export (`.html`, `.pdf` Doc & 16:9 Slides, `.docx`, `.xlsx`, `.pptx`).

pub mod clipboard;
pub mod export_html;
pub mod export_office;
pub mod export_pdf;
pub mod import;
pub mod prose;

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::DocError;
use crate::ast::DemenDocument;
use crate::calc::EvaluatedDocument;
use crate::render::RenderTheme;
use crate::storage::write_atomic;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DemenExportFormat {
    #[default]
    PdfDoc,
    PdfSlides,
    HtmlDoc,
    HtmlSlides,
    Docx,
    Xlsx,
    Pptx,
}

impl DemenExportFormat {
    pub const ALL: [DemenExportFormat; 7] = [
        Self::PdfDoc,
        Self::PdfSlides,
        Self::HtmlDoc,
        Self::HtmlSlides,
        Self::Docx,
        Self::Xlsx,
        Self::Pptx,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            Self::PdfDoc | Self::PdfSlides => "pdf",
            Self::HtmlDoc | Self::HtmlSlides => "html",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::PdfDoc => "PDF Tài liệu (A4)",
            Self::PdfSlides => "PDF Slide (16:9)",
            Self::HtmlDoc => "HTML Tài liệu",
            Self::HtmlSlides => "HTML Trình chiếu",
            Self::Docx => "Word (.docx)",
            Self::Xlsx => "Excel (.xlsx)",
            Self::Pptx => "PowerPoint (.pptx)",
        }
    }
}

/// Exports a parsed & evaluated `.demen` document to the requested target format bytes.
pub fn export_document(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    format: DemenExportFormat,
    theme: &RenderTheme,
) -> Result<Vec<u8>, DocError> {
    let empty = BTreeMap::new();
    export_document_with_assets(doc, eval, format, theme, &empty)
}

/// Exports a parsed & evaluated `.demen` document with embedded ZIP binary assets.
pub fn export_document_with_assets(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    format: DemenExportFormat,
    theme: &RenderTheme,
    assets: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, DocError> {
    match format {
        DemenExportFormat::HtmlDoc => Ok(export_html::export_html_document_with_assets(
            doc, eval, theme, assets,
        )
        .into_bytes()),
        DemenExportFormat::HtmlSlides => {
            Ok(export_html::export_html_slides_with_assets(doc, eval, theme, assets).into_bytes())
        }
        DemenExportFormat::PdfDoc => {
            export_pdf::export_pdf_document_with_assets(doc, eval, theme, assets)
        }
        DemenExportFormat::PdfSlides => {
            export_pdf::export_pdf_slides_with_assets(doc, eval, theme, assets)
        }
        DemenExportFormat::Docx => export_office::export_docx_with_assets(doc, eval, theme, assets),
        DemenExportFormat::Xlsx => export_office::export_xlsx(doc, eval),
        DemenExportFormat::Pptx => export_office::export_pptx_with_assets(doc, eval, theme, assets),
    }
}

/// Exports a `.demen` document directly to `path` using atomic disk replacement.
pub fn export_document_to_path(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    format: DemenExportFormat,
    theme: &RenderTheme,
    path: &Path,
) -> Result<(), DocError> {
    let empty = BTreeMap::new();
    export_document_to_path_with_assets(doc, eval, format, theme, &empty, path)
}

/// Exports a `.demen` document with embedded assets directly to `path`.
pub fn export_document_to_path_with_assets(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    format: DemenExportFormat,
    theme: &RenderTheme,
    assets: &BTreeMap<String, Vec<u8>>,
    path: &Path,
) -> Result<(), DocError> {
    let bytes = export_document_with_assets(doc, eval, format, theme, assets)?;
    write_atomic(path, &bytes)
}
