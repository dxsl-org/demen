//! In-memory Typst PDF exporters for `.demen` documents (A4) and 16:9 presentation slides,
//! embedding generated math/chart/plot/diagram SVGs as crisp vector graphics.
use std::collections::HashMap;
use std::fmt::Write;
use std::path::PathBuf;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, World};
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;

use crate::DocError;
use crate::ast::{Block, DemenDocument};
use crate::calc::EvaluatedDocument;
use crate::render::math::{MATH_FONTS, MATH_LIBRARY};
use crate::render::{
    RenderTheme, chart::render_chart, diagram::render_diagram, latex::latex_to_typst,
    plot::render_plot,
};
use crate::slides::{project_slides, render_slide_svg, resolve_inline_text};

struct TypstExportWorld {
    main: Source,
    files: HashMap<String, Bytes>,
}

impl World for TypstExportWorld {
    fn library(&self) -> &LazyHash<Library> {
        &MATH_LIBRARY
    }

    fn book(&self) -> &LazyHash<FontBook> {
        MATH_FONTS.book()
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::NotFound(PathBuf::from(format!("{id:?}"))))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let key = id.vpath().get_without_slash().replace('\\', "/");
        self.files
            .get(&key)
            .cloned()
            .ok_or_else(|| FileError::NotFound(PathBuf::from(key)))
    }

    fn font(&self, index: usize) -> Option<Font> {
        MATH_FONTS.font(index)
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

fn compile_typst_pdf(markup: String, files: HashMap<String, Bytes>) -> Result<Vec<u8>, DocError> {
    let world = TypstExportWorld {
        main: Source::detached(markup),
        files,
    };
    let doc: PagedDocument = typst::compile(&world).output.map_err(|errors| {
        DocError::Render(
            errors
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    typst_pdf::pdf(&doc, &PdfOptions::default()).map_err(|errors| {
        DocError::Render(
            errors
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>()
                .join("; "),
        )
    })
}

/// Exports a `.demen` document to a deterministic A4 vector PDF via Typst.
pub fn export_pdf_document(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
) -> Result<Vec<u8>, DocError> {
    let mut files: HashMap<String, Bytes> = HashMap::new();
    let mut out = String::with_capacity(8192);
    let title = doc.frontmatter.title.as_deref().unwrap_or("Tài liệu .demen");

    let _ = writeln!(out, "#set document(title: {}, date: none)", str_lit(title));
    out.push_str("#set page(paper: \"a4\", margin: (top: 2cm, bottom: 2cm, left: 2.5cm, right: 2cm), numbering: \"1\")\n");
    out.push_str("#set text(size: 11.5pt, lang: \"vi\")\n");
    out.push_str("#set par(leading: 0.7em, justify: true)\n");

    let mut visual_idx = 0usize;
    for block in &doc.blocks {
        match block {
            Block::Heading { level, inlines, .. } => {
                let text = resolve_inline_text(inlines, eval);
                let eq = "=".repeat((*level).clamp(1, 6) as usize);
                let _ = writeln!(out, "\n{eq} {}\n", esc_typst(&text));
            }
            Block::Paragraph { inlines, .. } => {
                let text = resolve_inline_text(inlines, eval);
                let _ = writeln!(out, "{}\n", esc_typst(&text));
            }
            Block::Sheet(sheet) => {
                if let Some(ev) = eval.sheet(&sheet.id) {
                    if let Some(t) = &ev.title {
                        let _ = writeln!(out, "*{}*\n", esc_typst(t));
                    }
                    let cols = ev.headers.len().max(1);
                    let _ = writeln!(out, "#table(columns: {cols}, stroke: 0.5pt + gray,");
                    for h in &ev.headers {
                        let _ = write!(out, "  [*{}*],", esc_typst(h.raw.trim()));
                    }
                    out.push('\n');
                    for row in &ev.rows {
                        for c in row {
                            let v = if !c.formatted.is_empty() {
                                &c.formatted
                            } else {
                                &c.raw
                            };
                            let _ = write!(out, "  [{}],", esc_typst(v.trim()));
                        }
                        out.push('\n');
                    }
                    out.push_str(")\n\n");
                }
            }
            Block::Chart(c) => {
                if let Ok(vis) = render_chart(c, eval, theme) {
                    let name = format!("visual-{visual_idx}.svg");
                    visual_idx += 1;
                    files.insert(name.clone(), Bytes::from_string(vis.svg));
                    let _ = writeln!(out, "#align(center)[#image({}, width: 92%)]\n", str_lit(&name));
                }
            }
            Block::Plot(p) => {
                if let Ok(vis) = render_plot(p, theme) {
                    let name = format!("visual-{visual_idx}.svg");
                    visual_idx += 1;
                    files.insert(name.clone(), Bytes::from_string(vis.svg));
                    let _ = writeln!(out, "#align(center)[#image({}, width: 92%)]\n", str_lit(&name));
                }
            }
            Block::Diagram(d) => {
                if let Ok(vis) = render_diagram(d, theme) {
                    let name = format!("visual-{visual_idx}.svg");
                    visual_idx += 1;
                    files.insert(name.clone(), Bytes::from_string(vis.svg));
                    let _ = writeln!(out, "#align(center)[#image({}, width: 92%)]\n", str_lit(&name));
                }
            }
            Block::MathDisplay { syntax, body, .. } => {
                let expr = match syntax {
                    crate::ast::MathSyntax::Latex => latex_to_typst(body),
                    crate::ast::MathSyntax::Typst => body.trim().to_owned(),
                };
                let _ = writeln!(out, "$ {expr} $\n");
            }
            Block::CodeBlock { body, .. } => {
                let _ = writeln!(
                    out,
                    "#block(fill: luma(245), inset: 8pt, radius: 4pt)[#raw({})]\n",
                    str_lit(body)
                );
            }
            Block::Slide(s) => {
                let st = s.title.as_deref().unwrap_or(&s.id);
                let _ = writeln!(out, "_Slide: {}_\n", esc_typst(st));
            }
            Block::ThematicBreak { .. } => {
                out.push_str("#line(length: 100%, stroke: 0.5pt + gray)\n");
            }
        }
    }

    compile_typst_pdf(out, files)
}

/// Exports projected `.demen` slides as a multi-page 16:9 (`960pt x 540pt`) vector PDF.
pub fn export_pdf_slides(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
) -> Result<Vec<u8>, DocError> {
    let slides = project_slides(doc, eval);
    if slides.is_empty() {
        return Err(DocError::Render("no slides to export to PDF".into()));
    }

    let mut files: HashMap<String, Bytes> = HashMap::new();
    let mut out = String::with_capacity(4096);
    let title = doc.frontmatter.title.as_deref().unwrap_or("Trình chiếu .demen");

    let _ = writeln!(out, "#set document(title: {}, date: none)", str_lit(title));
    out.push_str("#set page(width: 960pt, height: 540pt, margin: 0pt)\n");

    for (idx, slide) in slides.iter().enumerate() {
        let vis = render_slide_svg(slide, idx, slides.len(), eval, theme);
        let name = format!("slide-{idx}.svg");
        files.insert(name.clone(), Bytes::from_string(vis.svg));
        if idx > 0 {
            out.push_str("#pagebreak()\n");
        }
        let _ = writeln!(
            out,
            "#image({}, width: 960pt, height: 540pt)",
            str_lit(&name)
        );
    }

    compile_typst_pdf(out, files)
}

fn str_lit(s: &str) -> String {
    let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn esc_typst(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' | '#' | '$' | '*' | '_' | '<' | '>' | '@' | '[' | ']' | '`' | '~' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}
