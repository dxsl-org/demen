//! Offline engine bridging `dw-doc` parsing, formula evaluation, vector + image rendering,
//! structural edits, and Office interop for Demen UI.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use dw_doc::{
    Block, CellVal, DemenContainer, DemenExportFormat, Diagnostic, MathSyntax, RenderTheme,
    RenderedVisual, StorageMode, StoragePolicy, edit_sheet_cell, evaluate,
    export_document_to_path_with_assets, import_file_to_container, open_file, parse,
    project_slides, rasterize_svg_to_bgra, render_chart, render_diagram, render_math, render_plot,
    render_slide_svg_with_assets, resolve_inline_text, save_file, sheet_to_tsv,
    smart_paste_to_demen,
};
use lipos::prelude::Bitmap;

const MAX_CACHE_ENTRIES: usize = 160;

type MathCacheKey = (String, bool, bool, bool); // (body, is_typst, display, dark)

thread_local! {
    static MATH_SVG_CACHE: RefCell<HashMap<MathCacheKey, Result<RenderedVisual, String>>> =
        RefCell::new(HashMap::new());
    static SVG_BITMAP_CACHE: RefCell<HashMap<(u32, String), Bitmap>> =
        RefCell::new(HashMap::new());
}

/// Rasterizes an SVG into a Lipos `Bitmap` with a bounded thread-local cache so unchanged
/// equations, charts, diagrams, and slides render in O(1) across keystrokes.
pub fn cached_svg_bitmap(svg: &str, scale: f32) -> Result<Bitmap, String> {
    let key = (scale.to_bits(), svg.to_owned());
    if let Some(hit) = SVG_BITMAP_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Ok(hit);
    }
    let (w, h, bgra) = rasterize_svg_to_bgra(svg, scale).map_err(|e| e.to_string())?;
    let bmp = Bitmap::from_bgra(w, h, bgra)
        .ok_or_else(|| format!("invalid rasterized bitmap {w}x{h}"))?;
    SVG_BITMAP_CACHE.with(|c| {
        let mut map = c.borrow_mut();
        if map.len() >= MAX_CACHE_ENTRIES {
            map.clear();
        }
        map.insert(key, bmp.clone());
    });
    Ok(bmp)
}

fn cached_render_math(
    body: &str,
    syntax: MathSyntax,
    display: bool,
    dark: bool,
    theme: &RenderTheme,
) -> Result<RenderedVisual, dw_doc::DocError> {
    let key = (
        body.to_owned(),
        matches!(syntax, MathSyntax::Typst),
        display,
        dark,
    );
    if let Some(cached) = MATH_SVG_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return cached.map_err(dw_doc::DocError::Render);
    }
    let res = render_math(body, syntax, display, theme);
    MATH_SVG_CACHE.with(|c| {
        let mut map = c.borrow_mut();
        if map.len() >= MAX_CACHE_ENTRIES {
            map.clear();
        }
        map.insert(
            key,
            res.as_ref().map(Clone::clone).map_err(|e| e.to_string()),
        );
    });
    res
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetCellView {
    pub row: usize,
    pub col: usize,
    pub raw: String,
    pub formatted: String,
    pub is_formula: bool,
    pub is_error: bool,
    pub is_numeric: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineItem {
    pub block_index: usize,
    pub kind_icon: String,
    pub label: String,
    pub slide_index: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RenderedBlock {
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
        svg: String,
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

#[derive(Debug, Clone, PartialEq)]
pub struct SlideRenderItem {
    pub index: usize,
    pub id: String,
    pub title: String,
    pub layout: String,
    pub notes: Option<String>,
    pub svg: String,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DocumentSnapshot {
    pub title: String,
    pub blocks: Vec<RenderedBlock>,
    pub outline: Vec<OutlineItem>,
    pub slides: Vec<SlideRenderItem>,
    pub frontmatter_bibliography: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub sheet_count: usize,
    pub slide_count: usize,
    pub block_count: usize,
}

/// Decodes an embedded `.demen` ZIP image asset (PNG, JPEG, WebP, or SVG) into a Lipos `Bitmap`.
pub fn decode_asset_bitmap(asset_path: &str, bytes: &[u8]) -> Option<Bitmap> {
    let lower = asset_path.to_ascii_lowercase();
    if lower.ends_with(".svg") {
        let svg = std::str::from_utf8(bytes).ok()?;
        let (w, h, bgra) = rasterize_svg_to_bgra(svg, 1.5).ok()?;
        return Bitmap::from_bgra(w, h, bgra);
    }
    Bitmap::decode(bytes).ok()
}

fn slice_span(source: &str, start: usize, end: usize) -> String {
    source
        .get(start..end)
        .map(str::to_owned)
        .unwrap_or_default()
}

/// Parses, evaluates formulas + inline expressions, and renders SVG blocks + 16:9 slides.
pub fn evaluate_and_render(
    source: &str,
    assets: &BTreeMap<String, Vec<u8>>,
    dark: bool,
) -> Result<DocumentSnapshot, String> {
    let doc = parse(source).map_err(|e| e.to_string())?;
    let eval = evaluate(&doc);
    let theme = if dark {
        RenderTheme::dark()
    } else {
        RenderTheme::light()
    };

    let projected = project_slides(&doc, &eval);
    let total_slides = projected.len();
    let slides: Vec<SlideRenderItem> = projected
        .iter()
        .enumerate()
        .map(|(index, slide)| {
            let vis =
                render_slide_svg_with_assets(slide, index, total_slides, &eval, &theme, assets);
            SlideRenderItem {
                index,
                id: slide.id.clone(),
                title: slide.title.clone(),
                layout: slide.layout.clone(),
                notes: slide.notes.clone(),
                svg: vis.svg,
                width: vis.width,
                height: vis.height,
            }
        })
        .collect();

    let mut blocks = Vec::with_capacity(doc.blocks.len());
    let mut outline = Vec::new();
    let mut sheet_count = 0usize;

    for (block_index, block) in doc.blocks.iter().enumerate() {
        let span = block.span();
        let raw_source = slice_span(source, span.start, span.end);

        match block {
            Block::Heading {
                level,
                inlines,
                id,
                slide_marker,
                ..
            } => {
                let text = resolve_inline_text(inlines, &eval);
                let slide_index = if *slide_marker {
                    id.as_ref()
                        .and_then(|hid| slides.iter().position(|s| s.id == *hid))
                        .or_else(|| slides.iter().position(|s| s.title == text))
                } else {
                    None
                };
                let prefix = "#".repeat((*level as usize).clamp(1, 4));
                outline.push(OutlineItem {
                    block_index,
                    kind_icon: prefix,
                    label: text.clone(),
                    slide_index,
                });
                blocks.push(RenderedBlock::Heading {
                    block_index,
                    raw_source,
                    level: *level,
                    text,
                    slide_marker: *slide_marker,
                });
            }
            Block::Paragraph { inlines, .. } => {
                let text = resolve_inline_text(inlines, &eval);
                if let Some((alt, target)) = first_image_ref(&text) {
                    let label = if alt.is_empty() { target } else { alt };
                    outline.push(OutlineItem {
                        block_index,
                        kind_icon: "🖼".to_owned(),
                        label,
                        slide_index: None,
                    });
                }
                blocks.push(RenderedBlock::Paragraph {
                    block_index,
                    raw_source,
                    text,
                });
            }
            Block::Sheet(sheet) => {
                sheet_count += 1;
                if let Some(ev) = eval.sheet(&sheet.id) {
                    let headers = ev.headers.iter().map(|h| h.raw.clone()).collect();
                    let rows = ev
                        .rows
                        .iter()
                        .map(|r| {
                            r.iter()
                                .map(|c| SheetCellView {
                                    row: c.row,
                                    col: c.col,
                                    raw: c.raw.clone(),
                                    formatted: c.formatted.clone(),
                                    is_formula: c.raw.trim_start().starts_with('='),
                                    is_error: matches!(c.value, CellVal::Error(_)),
                                    is_numeric: matches!(c.value, CellVal::Number(_)),
                                })
                                .collect()
                        })
                        .collect();
                    let label = sheet
                        .title
                        .clone()
                        .unwrap_or_else(|| format!("Bảng {}", sheet.id));
                    outline.push(OutlineItem {
                        block_index,
                        kind_icon: "📊".to_owned(),
                        label,
                        slide_index: None,
                    });
                    blocks.push(RenderedBlock::Sheet {
                        block_index,
                        raw_source,
                        id: sheet.id.clone(),
                        title: sheet.title.clone(),
                        headers,
                        rows,
                    });
                }
            }
            Block::Chart(chart) => {
                let label = chart
                    .title
                    .clone()
                    .unwrap_or_else(|| format!("Biểu đồ {}", chart.id));
                outline.push(OutlineItem {
                    block_index,
                    kind_icon: "📈".to_owned(),
                    label,
                    slide_index: None,
                });
                blocks.push(render_visual_or_err(
                    block_index,
                    raw_source,
                    chart.id.clone(),
                    "chart",
                    chart.title.clone(),
                    render_chart(chart, &eval, &theme),
                ));
            }
            Block::Plot(plot) => {
                let label = plot
                    .title
                    .clone()
                    .unwrap_or_else(|| format!("Đồ thị {}", plot.id));
                outline.push(OutlineItem {
                    block_index,
                    kind_icon: "📉".to_owned(),
                    label,
                    slide_index: None,
                });
                blocks.push(render_visual_or_err(
                    block_index,
                    raw_source,
                    plot.id.clone(),
                    "plot",
                    plot.title.clone(),
                    render_plot(plot, &theme),
                ));
            }
            Block::Diagram(diagram) => {
                let label = diagram
                    .title
                    .clone()
                    .unwrap_or_else(|| format!("Sơ đồ {}", diagram.id));
                outline.push(OutlineItem {
                    block_index,
                    kind_icon: "🔀".to_owned(),
                    label,
                    slide_index: None,
                });
                blocks.push(render_visual_or_err(
                    block_index,
                    raw_source,
                    diagram.id.clone(),
                    "diagram",
                    diagram.title.clone(),
                    render_diagram(diagram, &theme),
                ));
            }
            Block::MathDisplay {
                syntax, body, id, ..
            } => {
                let kind = match syntax {
                    MathSyntax::Latex => "math:latex",
                    MathSyntax::Typst => "math:typst",
                };
                let vid = id.clone().unwrap_or_else(|| format!("math-{block_index}"));
                outline.push(OutlineItem {
                    block_index,
                    kind_icon: "∑".to_owned(),
                    label: id.clone().unwrap_or_else(|| "Công thức toán".to_owned()),
                    slide_index: None,
                });
                blocks.push(render_visual_or_err(
                    block_index,
                    raw_source,
                    vid,
                    kind,
                    None,
                    cached_render_math(body, *syntax, true, dark, &theme),
                ));
            }
            Block::Slide(slide) => {
                let slide_index = slides.iter().position(|s| s.id == slide.id).unwrap_or(0);
                let title = slides
                    .get(slide_index)
                    .map(|s| s.title.clone())
                    .or_else(|| slide.title.clone())
                    .unwrap_or_else(|| slide.id.clone());
                outline.push(OutlineItem {
                    block_index,
                    kind_icon: "🎞".to_owned(),
                    label: format!("Slide {}: {}", slide_index + 1, title),
                    slide_index: Some(slide_index),
                });
                blocks.push(RenderedBlock::SlideRef {
                    block_index,
                    raw_source,
                    slide_index,
                    title,
                    layout: slide.layout.clone(),
                });
            }
            Block::References(r) => {
                let title = r
                    .title
                    .clone()
                    .unwrap_or_else(|| "Tài liệu tham khảo".to_owned());
                let items: Vec<String> = if !eval.citations.is_empty() {
                    eval.citations
                        .iter()
                        .map(|c| format!("[{}] {}", c.number, c.text))
                        .collect()
                } else {
                    r.entries
                        .iter()
                        .enumerate()
                        .map(|(i, (_, text))| format!("[{}] {text}", i + 1))
                        .collect()
                };
                outline.push(OutlineItem {
                    block_index,
                    kind_icon: "📚".to_owned(),
                    label: title.clone(),
                    slide_index: None,
                });
                blocks.push(RenderedBlock::References {
                    block_index,
                    raw_source,
                    title,
                    items,
                });
            }
            Block::CodeBlock { lang, body, .. } => blocks.push(RenderedBlock::Code {
                block_index,
                raw_source,
                lang: lang.clone(),
                body: body.clone(),
            }),
            Block::ThematicBreak { .. } => blocks.push(RenderedBlock::ThematicBreak {
                block_index,
                raw_source,
            }),
        }
    }

    let title = doc
        .frontmatter
        .title
        .clone()
        .or_else(|| {
            blocks.iter().find_map(|b| match b {
                RenderedBlock::Heading { level: 1, text, .. } => Some(text.clone()),
                _ => None,
            })
        })
        .unwrap_or_else(|| "Tài liệu .demen".to_owned());

    let has_ref_block = doc.blocks.iter().any(|b| matches!(b, Block::References(_)));
    let frontmatter_bibliography: Vec<String> = if !has_ref_block && !eval.citations.is_empty() {
        eval.citations
            .iter()
            .map(|c| format!("[{}] {}", c.number, c.text))
            .collect()
    } else {
        Vec::new()
    };

    let block_count = blocks.len();
    let slide_count = slides.len();

    Ok(DocumentSnapshot {
        title,
        blocks,
        outline,
        slides,
        frontmatter_bibliography,
        diagnostics: eval.diagnostics,
        sheet_count,
        slide_count,
        block_count,
    })
}

fn first_image_ref(text: &str) -> Option<(String, String)> {
    let open = text.find("![")?;
    let after = &text[open + 2..];
    let close_alt = after.find("](")?;
    let alt = after[..close_alt].trim().to_owned();
    let url_rest = &after[close_alt + 2..];
    let close_url = url_rest.find(')')?;
    let target = url_rest[..close_url].trim().to_owned();
    (!target.is_empty()).then_some((alt, target))
}

fn render_visual_or_err(
    block_index: usize,
    raw_source: String,
    id: String,
    kind: &str,
    title: Option<String>,
    res: Result<dw_doc::RenderedVisual, dw_doc::DocError>,
) -> RenderedBlock {
    match res {
        Ok(v) => RenderedBlock::Visual {
            block_index,
            raw_source,
            id,
            kind: kind.to_owned(),
            title,
            svg: v.svg,
            width: v.width,
            height: v.height,
            error: None,
        },
        Err(e) => RenderedBlock::Visual {
            block_index,
            raw_source,
            id,
            kind: kind.to_owned(),
            title,
            svg: String::new(),
            width: 0.0,
            height: 0.0,
            error: Some(e.to_string()),
        },
    }
}

/// Opens a `.demen` (or `.md`) file from disk and builds its evaluated snapshot.
pub fn open_demen_file(
    path: &Path,
    dark: bool,
) -> Result<(DemenContainer, DocumentSnapshot), String> {
    let container = open_file(path).map_err(|e| e.to_string())?;
    let snapshot = evaluate_and_render(&container.source, &container.assets, dark)?;
    Ok((container, snapshot))
}

/// Saves a `.demen` container atomically using the requested storage policy.
pub fn save_demen_file(
    path: &Path,
    container: &DemenContainer,
    policy: StoragePolicy,
) -> Result<StorageMode, String> {
    save_file(path, container, policy).map_err(|e| e.to_string())
}

/// Applies a surgical cell edit and immediately returns `(updated_source, snapshot)`.
pub fn edit_cell_and_render(
    source: &str,
    assets: &BTreeMap<String, Vec<u8>>,
    sheet_id: &str,
    row_1based: usize,
    col_0based: usize,
    new_raw: &str,
    dark: bool,
) -> Result<(String, DocumentSnapshot), String> {
    let updated = edit_sheet_cell(source, sheet_id, row_1based, col_0based, new_raw)
        .map_err(|e| e.to_string())?;
    let snapshot = evaluate_and_render(&updated, assets, dark)?;
    Ok((updated, snapshot))
}

/// Imports `.xlsx`, `.docx`, `.pptx`, `.csv`, `.tsv`, or `.demen` into a fresh container + snapshot,
/// preserving embedded images from `.docx`/`.pptx` archives.
pub fn import_office_to_demen(
    path: &Path,
    dark: bool,
) -> Result<(DemenContainer, DocumentSnapshot), String> {
    let container = import_file_to_container(path).map_err(|e| e.to_string())?;
    let snapshot = evaluate_and_render(&container.source, &container.assets, dark)?;
    Ok((container, snapshot))
}

/// Exports `.demen` source + embedded assets to `.pdf`, `.html`, `.docx`, `.xlsx`, or `.pptx` on disk.
pub fn export_demen_to_path(
    source: &str,
    assets: &BTreeMap<String, Vec<u8>>,
    format: DemenExportFormat,
    out_path: &Path,
    dark: bool,
) -> Result<String, String> {
    let doc = parse(source).map_err(|e| e.to_string())?;
    let eval = evaluate(&doc);
    let theme = if dark {
        RenderTheme::dark()
    } else {
        RenderTheme::light()
    };
    export_document_to_path_with_assets(&doc, &eval, format, &theme, assets, out_path)
        .map_err(|e| e.to_string())?;
    Ok(out_path.to_string_lossy().into_owned())
}

/// Converts pasted Excel TSV / Word HTML into a `.demen` block and appends it to `source`.
pub fn smart_paste_append(
    source: &str,
    assets: &BTreeMap<String, Vec<u8>>,
    pasted: &str,
    sheet_id: &str,
    dark: bool,
) -> Result<(String, DocumentSnapshot), String> {
    let block = smart_paste_to_demen(pasted, sheet_id);
    if block.is_empty() {
        return Err("Nội dung dán trống.".to_owned());
    }
    let sep = if source.trim().is_empty() || source.ends_with("\n\n") {
        ""
    } else if source.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let updated = format!("{source}{sep}{block}\n");
    let snapshot = evaluate_and_render(&updated, assets, dark)?;
    Ok((updated, snapshot))
}

/// Extracts an evaluated sheet as Excel-ready TSV (preserving formulas when `include_formulas` is true).
pub fn copy_sheet_as_tsv(
    source: &str,
    sheet_id: &str,
    include_formulas: bool,
) -> Result<String, String> {
    let doc = parse(source).map_err(|e| e.to_string())?;
    let eval = evaluate(&doc);
    let sheet = eval
        .sheet(sheet_id)
        .ok_or_else(|| format!("Không tìm thấy bảng `{sheet_id}`."))?;
    Ok(sheet_to_tsv(sheet, include_formulas))
}
