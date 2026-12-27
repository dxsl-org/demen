//! 16:9 slide projection (`:::slide` blocks and `{.slide}` headings) + SVG presentation cards.
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

use serde::{Deserialize, Serialize};

use crate::ast::{Block, DemenDocument, Inline, SheetBlock};
use crate::calc::EvaluatedDocument;
use crate::render::{
    RenderTheme, RenderedVisual, chart::render_chart, diagram::render_diagram, math::render_math,
    plot::render_plot, truncate_chars, xml_esc,
};
use crate::storage::{encode_base64, lookup_asset, mime_for_asset_path};

const SLIDE_W: f32 = 960.0;
const SLIDE_H: f32 = 540.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectedSlide {
    pub id: String,
    pub layout: String,
    pub title: String,
    pub blocks: Vec<Block>,
    pub notes: Option<String>,
}

/// Resolves inline spans (`{{expr}}`, `@ref`, inline math, citations, code) into display text.
pub fn resolve_inline_text(inlines: &[Inline], eval: &EvaluatedDocument) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(t) => out.push_str(t),
            Inline::Code(c) => {
                out.push('`');
                out.push_str(c);
                out.push('`');
            }
            Inline::Expr { raw, span, .. } => {
                if let Some(found) = eval.exprs.iter().find(|e| e.span == *span) {
                    out.push_str(&found.formatted);
                } else {
                    out.push_str(raw);
                }
            }
            Inline::MathInline { body, .. } => {
                out.push_str(&crate::interop::prose::format_inline_math_unicode(
                    body.trim(),
                ));
            }
            Inline::CrossRef { kind, id, .. } => {
                if let Some(target) = eval.resolve_ref(*kind, id) {
                    out.push_str(&target.label);
                } else {
                    out.push('@');
                    out.push_str(id);
                }
            }
            Inline::Citation { key, .. } => {
                out.push_str(&eval.format_citation(key));
            }
        }
    }
    out
}

/// Collects explicit `:::slide` containers and sections headed by `{.slide}` headings.
pub fn project_slides(doc: &DemenDocument, eval: &EvaluatedDocument) -> Vec<ProjectedSlide> {
    let mut slides = Vec::new();
    let mut i = 0usize;
    let blocks = &doc.blocks;

    while i < blocks.len() {
        match &blocks[i] {
            Block::Slide(slide) => {
                let raw_title = slide.title.clone().unwrap_or_else(|| slide.id.clone());
                let title = slide
                    .blocks
                    .iter()
                    .find_map(|b| match b {
                        Block::Heading { inlines, .. } => Some(resolve_inline_text(inlines, eval)),
                        _ => None,
                    })
                    .unwrap_or(raw_title);
                slides.push(ProjectedSlide {
                    id: slide.id.clone(),
                    layout: slide.layout.clone(),
                    title,
                    blocks: slide.blocks.clone(),
                    notes: slide.notes.clone(),
                });
                i += 1;
            }
            Block::Heading {
                level,
                inlines,
                id,
                slide_marker: true,
                ..
            } => {
                let base_level = *level;
                let slide_id = id
                    .clone()
                    .unwrap_or_else(|| format!("heading-slide-{}", slides.len() + 1));
                let title = resolve_inline_text(inlines, eval);
                let mut body = Vec::new();
                i += 1;
                while i < blocks.len() {
                    match &blocks[i] {
                        Block::Slide(_) => break,
                        Block::Heading {
                            level: next_lvl, ..
                        } if *next_lvl <= base_level => break,
                        other => {
                            body.push(other.clone());
                            i += 1;
                        }
                    }
                }
                slides.push(ProjectedSlide {
                    id: slide_id,
                    layout: "default".to_owned(),
                    title,
                    blocks: body,
                    notes: None,
                });
            }
            _ => {
                i += 1;
            }
        }
    }

    slides
}

/// Extracts `![alt](target)` Markdown image references from `text` and returns
/// `(images, text_without_image_tags)`.
pub(crate) fn extract_markdown_images(text: &str) -> (Vec<(String, String)>, String) {
    let mut images = Vec::new();
    let mut stripped = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find("![") {
        stripped.push_str(&rest[..open]);
        let after_bang = &rest[open + 2..];
        if let Some(close_alt) = after_bang.find("](")
            && !after_bang[..close_alt].contains('\n')
        {
            let alt = &after_bang[..close_alt];
            let after_paren = &after_bang[close_alt + 2..];
            if let Some(close_url) = after_paren.find(')')
                && !after_paren[..close_url].contains('\n')
            {
                let target = after_paren[..close_url].trim();
                if !target.is_empty() {
                    images.push((alt.trim().to_owned(), target.to_owned()));
                    rest = &after_paren[close_url + 1..];
                    continue;
                }
            }
        }
        stripped.push_str("![");
        rest = after_bang;
    }
    stripped.push_str(rest);
    (images, stripped)
}

/// Renders a single [`ProjectedSlide`] into a 16:9 (`960 x 540`) presentation SVG card
/// with no external binary assets.
pub fn render_slide_svg(
    slide: &ProjectedSlide,
    index_0based: usize,
    total: usize,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
) -> RenderedVisual {
    let empty = BTreeMap::new();
    render_slide_svg_with_assets(slide, index_0based, total, eval, theme, &empty)
}

/// Renders a single [`ProjectedSlide`] into a 16:9 (`960 x 540`) presentation SVG card,
/// embedding any matching `.demen` ZIP `assets/...` images as SVG data URIs.
pub fn render_slide_svg_with_assets(
    slide: &ProjectedSlide,
    index_0based: usize,
    total: usize,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
    assets: &BTreeMap<String, Vec<u8>>,
) -> RenderedVisual {
    let mut svg = String::with_capacity(8192);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{SLIDE_W}\" height=\"{SLIDE_H}\" viewBox=\"0 0 {SLIDE_W} {SLIDE_H}\" font-family=\"{}\">",
        xml_esc(&theme.font_family)
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{SLIDE_W}\" height=\"{SLIDE_H}\" rx=\"10\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.5\"/>",
        xml_esc(&theme.surface),
        xml_esc(&theme.grid)
    );
    // Header accent stripe + title
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{SLIDE_W}\" height=\"6\" fill=\"{}\"/>",
        xml_esc(&theme.accent)
    );
    let _ = writeln!(
        svg,
        "  <text x=\"42\" y=\"54\" font-size=\"24\" font-weight=\"700\" fill=\"{}\">{}</text>",
        xml_esc(&theme.text),
        xml_esc(&truncate_chars(&slide.title, 54))
    );
    let _ = writeln!(
        svg,
        "  <line x1=\"42\" y1=\"72\" x2=\"{:.1}\" y2=\"72\" stroke=\"{}\" stroke-width=\"1.2\"/>",
        SLIDE_W - 42.0,
        xml_esc(&theme.grid)
    );

    let (text_blocks, visual_blocks) = partition_blocks(&slide.blocks);
    let slide_images = collect_slide_images(&text_blocks, eval, assets);
    let has_text = has_non_empty_text(&text_blocks, eval);
    let has_visual = !visual_blocks.is_empty() || !slide_images.is_empty();
    let use_split = (slide.layout.eq_ignore_ascii_case("split")
        || slide.layout.eq_ignore_ascii_case("two-col"))
        || (has_text && has_visual);

    let content_top = 94.0f64;
    let content_bottom = (SLIDE_H - 44.0) as f64;
    let content_h = content_bottom - content_top;

    if use_split && has_text && has_visual {
        draw_text_column(
            &mut svg,
            &text_blocks,
            eval,
            theme,
            44.0,
            content_top,
            408.0,
            content_bottom,
            44,
        );
        draw_visual_column(
            &mut svg,
            &visual_blocks,
            &slide_images,
            index_0based,
            eval,
            theme,
            474.0,
            content_top,
            444.0,
            content_h,
        );
    } else if has_text && !has_visual {
        draw_text_column(
            &mut svg,
            &text_blocks,
            eval,
            theme,
            44.0,
            content_top,
            872.0,
            content_bottom,
            82,
        );
    } else if !has_text && has_visual {
        draw_visual_column(
            &mut svg,
            &visual_blocks,
            &slide_images,
            index_0based,
            eval,
            theme,
            44.0,
            content_top,
            872.0,
            content_h,
        );
    }

    // Footer bar
    let _ = writeln!(
        svg,
        "  <text x=\"42\" y=\"{:.1}\" font-size=\"11\" fill=\"{}\">{}</text>",
        SLIDE_H - 18.0,
        xml_esc(&theme.muted),
        xml_esc(&slide.id)
    );
    let _ = writeln!(
        svg,
        "  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"11\" font-weight=\"600\" fill=\"{}\">{} / {}</text>",
        SLIDE_W - 42.0,
        SLIDE_H - 18.0,
        xml_esc(&theme.muted),
        index_0based + 1,
        total.max(1)
    );
    svg.push_str("</svg>\n");

    RenderedVisual {
        svg,
        width: SLIDE_W,
        height: SLIDE_H,
    }
}

fn partition_blocks(blocks: &[Block]) -> (Vec<&Block>, Vec<&Block>) {
    let mut text = Vec::new();
    let mut visual = Vec::new();
    let mut skipped_title_heading = false;
    for b in blocks {
        match b {
            Block::Heading { level, .. } if !skipped_title_heading && *level <= 2 => {
                skipped_title_heading = true;
            }
            Block::Heading { .. } | Block::Paragraph { .. } | Block::CodeBlock { .. } => {
                text.push(b);
            }
            Block::Sheet(_)
            | Block::Chart(_)
            | Block::Plot(_)
            | Block::Diagram(_)
            | Block::MathDisplay { .. } => {
                visual.push(b);
            }
            Block::Slide(_) | Block::References(_) | Block::ThematicBreak { .. } => {}
        }
    }
    (text, visual)
}

#[allow(clippy::too_many_arguments)]
fn draw_text_column(
    svg: &mut String,
    blocks: &[&Block],
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
    x: f64,
    start_y: f64,
    _col_w: f64,
    max_y: f64,
    wrap_chars: usize,
) {
    let mut y = start_y + 14.0;
    for block in blocks {
        if y > max_y - 12.0 {
            break;
        }
        match block {
            Block::Heading { inlines, .. } => {
                let txt = resolve_inline_text(inlines, eval);
                for line in wrap_lines(&txt, wrap_chars) {
                    if y > max_y {
                        break;
                    }
                    let _ = writeln!(
                        svg,
                        "  <text x=\"{x:.1}\" y=\"{y:.1}\" font-size=\"17\" font-weight=\"600\" fill=\"{}\">{}</text>",
                        xml_esc(&theme.accent),
                        xml_esc(&line)
                    );
                    y += 24.0;
                }
                y += 6.0;
            }
            Block::Paragraph { inlines, .. } => {
                let raw = resolve_inline_text(inlines, eval);
                let (_, stripped) = extract_markdown_images(&raw);
                for para_line in stripped.lines() {
                    let trimmed = para_line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let (is_bullet, content) = if let Some(rest) = trimmed.strip_prefix("- ") {
                        (true, rest.trim())
                    } else if let Some(rest) = trimmed.strip_prefix("* ") {
                        (true, rest.trim())
                    } else {
                        (false, trimmed)
                    };
                    let clean = strip_inline_md(content);
                    let wrapped = wrap_lines(
                        &clean,
                        wrap_chars.saturating_sub(if is_bullet { 3 } else { 0 }),
                    );
                    for (li, line) in wrapped.iter().enumerate() {
                        if y > max_y {
                            break;
                        }
                        if is_bullet && li == 0 {
                            let _ = writeln!(
                                svg,
                                "  <circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"3.2\" fill=\"{}\"/>",
                                x + 6.0,
                                y - 5.0,
                                xml_esc(&theme.accent)
                            );
                        }
                        let tx = if is_bullet { x + 18.0 } else { x };
                        let _ = writeln!(
                            svg,
                            "  <text x=\"{tx:.1}\" y=\"{y:.1}\" font-size=\"15.5\" fill=\"{}\">{}</text>",
                            xml_esc(&theme.text),
                            xml_esc(line)
                        );
                        y += 23.0;
                    }
                    y += 6.0;
                }
            }
            Block::CodeBlock { body, .. } => {
                for line in body.lines().take(6) {
                    if y > max_y {
                        break;
                    }
                    let _ = writeln!(
                        svg,
                        "  <text x=\"{:.1}\" y=\"{y:.1}\" font-size=\"12.5\" fill=\"{}\">{}</text>",
                        x + 8.0,
                        xml_esc(&theme.muted),
                        xml_esc(&truncate_chars(line, wrap_chars))
                    );
                    y += 18.0;
                }
                y += 8.0;
            }
            _ => {}
        }
    }
}

enum VisualSlot<'a> {
    Block(&'a Block),
    AssetImage {
        alt: String,
        mime: &'static str,
        b64: String,
    },
}

fn collect_slide_images(
    text_blocks: &[&Block],
    eval: &EvaluatedDocument,
    assets: &BTreeMap<String, Vec<u8>>,
) -> Vec<(String, &'static str, String)> {
    if assets.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for b in text_blocks {
        if let Block::Paragraph { inlines, .. } = b {
            let raw = resolve_inline_text(inlines, eval);
            let (imgs, _) = extract_markdown_images(&raw);
            for (alt, target) in imgs {
                if let Some((key, data)) = lookup_asset(assets, &target) {
                    out.push((alt, mime_for_asset_path(key), encode_base64(data)));
                }
            }
        }
    }
    out
}

fn has_non_empty_text(text_blocks: &[&Block], eval: &EvaluatedDocument) -> bool {
    text_blocks.iter().any(|b| match b {
        Block::Heading { .. } | Block::CodeBlock { .. } => true,
        Block::Paragraph { inlines, .. } => {
            let raw = resolve_inline_text(inlines, eval);
            let (_, stripped) = extract_markdown_images(&raw);
            !stripped.trim().is_empty()
        }
        _ => false,
    })
}

#[allow(clippy::too_many_arguments)]
fn draw_visual_column(
    svg: &mut String,
    blocks: &[&Block],
    images: &[(String, &'static str, String)],
    slide_idx: usize,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    let mut slots: Vec<VisualSlot<'_>> = Vec::new();
    for b in blocks {
        slots.push(VisualSlot::Block(b));
    }
    for (alt, mime, b64) in images {
        slots.push(VisualSlot::AssetImage {
            alt: alt.clone(),
            mime,
            b64: b64.clone(),
        });
    }

    let count = slots.len().min(2);
    if count == 0 {
        return;
    }
    let slot_gap = 12.0;
    let slot_h = (h - slot_gap * (count as f64 - 1.0)) / count as f64;

    for (bi, slot) in slots.into_iter().take(count).enumerate() {
        let sy = y + bi as f64 * (slot_h + slot_gap);
        match slot {
            VisualSlot::Block(Block::Sheet(sheet)) => {
                draw_sheet_table_svg(svg, sheet, eval, theme, x, sy, w, slot_h);
            }
            VisualSlot::Block(Block::Chart(c)) => {
                if let Ok(vis) = render_chart(c, eval, theme) {
                    embed_nested_svg(svg, &vis, x, sy, w, slot_h, &format!("s{slide_idx}b{bi}-"));
                }
            }
            VisualSlot::Block(Block::Plot(p)) => {
                if let Ok(vis) = render_plot(p, theme) {
                    embed_nested_svg(svg, &vis, x, sy, w, slot_h, &format!("s{slide_idx}b{bi}-"));
                }
            }
            VisualSlot::Block(Block::Diagram(d)) => {
                if let Ok(vis) = render_diagram(d, theme) {
                    embed_nested_svg(svg, &vis, x, sy, w, slot_h, &format!("s{slide_idx}b{bi}-"));
                }
            }
            VisualSlot::Block(Block::MathDisplay { syntax, body, .. }) => {
                if let Ok(vis) = render_math(body, *syntax, true, theme) {
                    embed_nested_svg(svg, &vis, x, sy, w, slot_h, &format!("s{slide_idx}b{bi}-"));
                }
            }
            VisualSlot::Block(_) => {}
            VisualSlot::AssetImage { alt, mime, b64 } => {
                let caption_h = if alt.is_empty() { 0.0 } else { 20.0 };
                let img_h = (slot_h - caption_h).max(40.0);
                let _ = writeln!(
                    svg,
                    "  <rect x=\"{x:.1}\" y=\"{sy:.1}\" width=\"{w:.1}\" height=\"{img_h:.1}\" rx=\"6\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"/>",
                    xml_esc(&theme.bg),
                    xml_esc(&theme.grid)
                );
                let _ = writeln!(
                    svg,
                    "  <image href=\"data:{mime};base64,{b64}\" x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" preserveAspectRatio=\"xMidYMid meet\"/>",
                    x + 6.0,
                    sy + 6.0,
                    (w - 12.0).max(20.0),
                    (img_h - 12.0).max(20.0)
                );
                if !alt.is_empty() {
                    let _ = writeln!(
                        svg,
                        "  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11.5\" fill=\"{}\">{}</text>",
                        x + w * 0.5,
                        sy + img_h + 15.0,
                        xml_esc(&theme.muted),
                        xml_esc(&truncate_chars(&alt, 52))
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_sheet_table_svg(
    svg: &mut String,
    sheet: &SheetBlock,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    let Some(eval_sheet) = eval.sheet(&sheet.id) else {
        return;
    };
    let cols = eval_sheet.headers.len().max(1);
    let col_w = w / cols as f64;
    let row_h = 28.0f64;
    let max_rows = ((h - 24.0) / row_h).floor().max(1.0) as usize;
    let mut cy = y;

    if let Some(title) = &eval_sheet.title {
        let _ = writeln!(
            svg,
            "  <text x=\"{x:.1}\" y=\"{:.1}\" font-size=\"13\" font-weight=\"600\" fill=\"{}\">{}</text>",
            cy + 14.0,
            xml_esc(&theme.text),
            xml_esc(&truncate_chars(title, 44))
        );
        cy += 22.0;
    }

    // Header row
    let _ = writeln!(
        svg,
        "  <rect x=\"{x:.1}\" y=\"{cy:.1}\" width=\"{w:.1}\" height=\"{row_h:.1}\" rx=\"4\" fill=\"{}\"/>",
        xml_esc(&theme.accent)
    );
    for (ci, hdr) in eval_sheet.headers.iter().enumerate() {
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12\" font-weight=\"600\" fill=\"#FFFFFF\">{}</text>",
            x + ci as f64 * col_w + 8.0,
            cy + 18.0,
            xml_esc(&truncate_chars(&hdr.raw, 18))
        );
    }
    cy += row_h;

    for (ri, row) in eval_sheet
        .rows
        .iter()
        .take(max_rows.saturating_sub(1))
        .enumerate()
    {
        let bg = if ri.is_multiple_of(2) {
            &theme.bg
        } else {
            &theme.surface
        };
        let _ = writeln!(
            svg,
            "  <rect x=\"{x:.1}\" y=\"{cy:.1}\" width=\"{w:.1}\" height=\"{row_h:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"0.6\"/>",
            xml_esc(bg),
            xml_esc(&theme.grid)
        );
        for (ci, cell) in row.iter().enumerate() {
            let txt = if !cell.formatted.is_empty() {
                &cell.formatted
            } else {
                &cell.raw
            };
            let _ = writeln!(
                svg,
                "  <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12\" fill=\"{}\">{}</text>",
                x + ci as f64 * col_w + 8.0,
                cy + 18.0,
                xml_esc(&theme.text),
                xml_esc(&truncate_chars(txt, 18))
            );
        }
        cy += row_h;
    }
}

fn embed_nested_svg(
    out: &mut String,
    vis: &RenderedVisual,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    id_prefix: &str,
) {
    let Some(open_start) = vis.svg.find("<svg") else {
        return;
    };
    let Some(open_end_rel) = vis.svg[open_start..].find('>') else {
        return;
    };
    let open_tag = &vis.svg[open_start..open_start + open_end_rel + 1];
    let after_open = &vis.svg[open_start + open_end_rel + 1..];
    let Some(close_pos) = after_open.rfind("</svg>") else {
        return;
    };
    let body = &after_open[..close_pos];
    let vb = extract_viewbox(open_tag)
        .unwrap_or_else(|| format!("0 0 {} {}", vis.width.max(1.0), vis.height.max(1.0)));

    let scoped = scope_svg_ids(body, id_prefix);
    let _ = writeln!(
        out,
        "  <svg x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" viewBox=\"{vb}\" preserveAspectRatio=\"xMidYMid meet\">\n{scoped}\n  </svg>"
    );
}

fn extract_viewbox(tag: &str) -> Option<String> {
    let needle = "viewBox=\"";
    let start = tag.find(needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(tag[start..start + end].to_owned())
}

fn scope_svg_ids(body: &str, prefix: &str) -> String {
    let mut ids = HashSet::new();
    let mut search = body;
    while let Some(pos) = search.find("id=\"") {
        let rest = &search[pos + 4..];
        if let Some(end) = rest.find('"') {
            let id = &rest[..end];
            if !id.is_empty() {
                ids.insert(id.to_owned());
            }
            search = &rest[end + 1..];
        } else {
            break;
        }
    }
    if ids.is_empty() {
        return body.to_owned();
    }
    let mut out = body.to_owned();
    for id in ids {
        let prefixed = format!("{prefix}{id}");
        out = out.replace(&format!("id=\"{id}\""), &format!("id=\"{prefixed}\""));
        out = out.replace(&format!("url(#{id})"), &format!("url(#{prefixed})"));
        out = out.replace(&format!("href=\"#{id}\""), &format!("href=\"#{prefixed}\""));
        out = out.replace(
            &format!("xlink:href=\"#{id}\""),
            &format!("xlink:href=\"#{prefixed}\""),
        );
    }
    out
}

fn strip_inline_md(s: &str) -> String {
    s.replace("**", "").replace("__", "").replace('`', "")
}

fn wrap_lines(text: &str, max_chars: usize) -> Vec<String> {
    let max_c = max_chars.max(12);
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut cur_len = 0usize;
    for word in text.split_whitespace() {
        let wlen = word.chars().count();
        if cur_len == 0 {
            cur.push_str(word);
            cur_len = wlen;
        } else if cur_len + 1 + wlen <= max_c {
            cur.push(' ');
            cur.push_str(word);
            cur_len += 1 + wlen;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur.push_str(word);
            cur_len = wlen;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}
