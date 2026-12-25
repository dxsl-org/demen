//! Self-contained HTML5 exports for `.demen` documents and 16:9 interactive slide decks.
use std::collections::BTreeMap;
use std::fmt::Write;

use crate::ast::{Block, DemenDocument, MathSyntax};
use crate::calc::EvaluatedDocument;
use crate::render::{
    RenderTheme, chart::render_chart, diagram::render_diagram, math::render_math,
    plot::render_plot, xml_esc,
};
use crate::slides::{
    extract_markdown_images, project_slides, render_slide_svg_with_assets, resolve_inline_text,
};
use crate::storage::{encode_base64, lookup_asset, mime_for_asset_path};

/// Exports a `.demen` document into a standalone single-file HTML5 document with a theme toggle.
pub fn export_html_document(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
) -> String {
    let empty = BTreeMap::new();
    export_html_document_with_assets(doc, eval, theme, &empty)
}

/// Exports a `.demen` document into a standalone HTML5 document with embedded ZIP image data URIs.
pub fn export_html_document_with_assets(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
    assets: &BTreeMap<String, Vec<u8>>,
) -> String {
    let title = doc.frontmatter.title.as_deref().unwrap_or("Tài liệu .demen");
    let mut body = String::with_capacity(8192);

    for block in &doc.blocks {
        match block {
            Block::Heading {
                level,
                inlines,
                id,
                ..
            } => {
                let text = resolve_inline_text(inlines, eval);
                let tag = (*level).clamp(1, 6);
                let id_attr = id
                    .as_deref()
                    .map(|i| format!(" id=\"{}\"", xml_esc(i)))
                    .unwrap_or_default();
                let _ = writeln!(body, "<h{tag}{id_attr}>{}</h{tag}>", xml_esc(&text));
            }
            Block::Paragraph { inlines, .. } => {
                let text = resolve_inline_text(inlines, eval);
                let (imgs, stripped) = extract_markdown_images(&text);
                if !stripped.trim().is_empty() {
                    let _ = writeln!(body, "<p>{}</p>", xml_esc(stripped.trim()));
                }
                for (alt, target) in imgs {
                    if let Some((key, data)) = lookup_asset(assets, &target) {
                        let mime = mime_for_asset_path(key);
                        let b64 = encode_base64(data);
                        let cap = if alt.is_empty() {
                            String::new()
                        } else {
                            format!("<figcaption>{}</figcaption>", xml_esc(&alt))
                        };
                        let _ = writeln!(
                            body,
                            "<figure class=\"visual\"><img src=\"data:{mime};base64,{b64}\" alt=\"{}\" style=\"max-width:100%;height:auto;border-radius:6px;\"/>{cap}</figure>",
                            xml_esc(&alt)
                        );
                    } else {
                        let _ = writeln!(body, "<p>[Ảnh: {} ({})]</p>", xml_esc(&alt), xml_esc(&target));
                    }
                }
            }
            Block::Sheet(sheet) => {
                if let Some(ev) = eval.sheet(&sheet.id) {
                    if let Some(t) = &ev.title {
                        let _ = writeln!(body, "<h4>{}</h4>", xml_esc(t));
                    }
                    body.push_str("<div class=\"table-wrap\"><table><thead><tr>");
                    for h in &ev.headers {
                        let _ = write!(body, "<th>{}</th>", xml_esc(h.raw.trim()));
                    }
                    body.push_str("</tr></thead><tbody>");
                    for row in &ev.rows {
                        body.push_str("<tr>");
                        for cell in row {
                            let val = if !cell.formatted.is_empty() {
                                &cell.formatted
                            } else {
                                &cell.raw
                            };
                            let _ = write!(body, "<td>{}</td>", xml_esc(val.trim()));
                        }
                        body.push_str("</tr>");
                    }
                    body.push_str("</tbody></table></div>");
                }
            }
            Block::Chart(c) => {
                if let Ok(vis) = render_chart(c, eval, theme) {
                    let _ = writeln!(body, "<figure class=\"visual\">{}</figure>", vis.svg);
                }
            }
            Block::Plot(p) => {
                if let Ok(vis) = render_plot(p, theme) {
                    let _ = writeln!(body, "<figure class=\"visual\">{}</figure>", vis.svg);
                }
            }
            Block::Diagram(d) => {
                if let Ok(vis) = render_diagram(d, theme) {
                    let _ = writeln!(body, "<figure class=\"visual\">{}</figure>", vis.svg);
                }
            }
            Block::MathDisplay { syntax, body: m, .. } => {
                if let Ok(vis) = render_math(m, *syntax, true, theme) {
                    let _ = writeln!(body, "<div class=\"math\">{}</div>", vis.svg);
                } else {
                    let tag = match syntax {
                        MathSyntax::Latex => "latex",
                        MathSyntax::Typst => "typst",
                    };
                    let _ = writeln!(
                        body,
                        "<pre data-math=\"{tag}\"><code>{}</code></pre>",
                        xml_esc(m)
                    );
                }
            }
            Block::Slide(s) => {
                let stitle = s.title.as_deref().unwrap_or(&s.id);
                let _ = writeln!(
                    body,
                    "<div class=\"slide-ref\">Slide: <strong>{}</strong></div>",
                    xml_esc(stitle)
                );
            }
            Block::CodeBlock { body: code, .. } => {
                let _ = writeln!(body, "<pre><code>{}</code></pre>", xml_esc(code));
            }
            Block::ThematicBreak { .. } => body.push_str("<hr/>"),
        }
    }

    format!(
        r#"<!DOCTYPE html>
<html lang="vi" data-theme="light">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>{title}</title>
<style>
:root {{ --bg: #FAF8F4; --fg: #1F242D; --card: #FFFFFF; --border: #E2DFD7; --accent: #254E70; }}
html[data-theme="dark"] {{ --bg: #181A1F; --fg: #EAECEF; --card: #22252D; --border: #343944; --accent: #5FA8E6; }}
body {{ margin: 0; font-family: "Segoe UI", Arial, sans-serif; background: var(--bg); color: var(--fg); line-height: 1.6; }}
main {{ max-width: 860px; margin: 0 auto; padding: 28px 20px 64px; }}
header {{ display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid var(--border); padding-bottom: 12px; margin-bottom: 24px; }}
button {{ background: var(--accent); color: #fff; border: 0; border-radius: 6px; padding: 6px 12px; cursor: pointer; }}
table {{ border-collapse: collapse; width: 100%; margin: 12px 0; background: var(--card); }}
th, td {{ border: 1px solid var(--border); padding: 8px 10px; text-align: left; }}
th {{ background: var(--accent); color: #fff; }}
figure.visual, .math {{ background: var(--card); border: 1px solid var(--border); border-radius: 8px; padding: 12px; margin: 16px 0; text-align: center; overflow-x: auto; }}
svg {{ max-width: 100%; height: auto; }}
pre {{ background: var(--card); border: 1px solid var(--border); padding: 12px; border-radius: 6px; overflow-x: auto; }}
.slide-ref {{ border-left: 3px solid var(--accent); padding: 6px 12px; background: var(--card); margin: 10px 0; }}
</style>
</head>
<body>
<main>
<header>
  <h1>{title}</h1>
  <button onclick="document.documentElement.dataset.theme = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark'">Đổi giao diện</button>
</header>
{body}
</main>
</body>
</html>
"#,
        title = xml_esc(title),
        body = body
    )
}

/// Exports projected `.demen` slides into an interactive 16:9 HTML presentation deck with speaker notes.
pub fn export_html_slides(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
) -> String {
    let empty = BTreeMap::new();
    export_html_slides_with_assets(doc, eval, theme, &empty)
}

/// Exports projected `.demen` slides into a 16:9 HTML presentation deck with embedded ZIP image data URIs.
pub fn export_html_slides_with_assets(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
    assets: &BTreeMap<String, Vec<u8>>,
) -> String {
    let title = doc.frontmatter.title.as_deref().unwrap_or("Trình chiếu .demen");
    let slides = project_slides(doc, eval);
    let total = slides.len().max(1);

    let mut sections = String::with_capacity(8192);
    for (idx, slide) in slides.iter().enumerate() {
        let vis = render_slide_svg_with_assets(slide, idx, slides.len(), eval, theme, assets);
        let active = if idx == 0 { " active" } else { "" };
        let notes = slide
            .notes
            .as_deref()
            .map(|n| format!("<aside class=\"notes\"><strong>Ghi chú:</strong> {}</aside>", xml_esc(n)))
            .unwrap_or_default();
        let _ = writeln!(
            sections,
            "<section class=\"slide{active}\" data-index=\"{idx}\"><div class=\"frame\">{}</div>{notes}</section>",
            vis.svg
        );
    }

    format!(
        r#"<!DOCTYPE html>
<html lang="vi" data-theme="light">
<head>
<meta charset="utf-8"/>
<title>{title}</title>
<style>
:root {{ --bg: #FAF8F4; --fg: #1F242D; --card: #FFFFFF; --border: #E2DFD7; --accent: #254E70; }}
html[data-theme="dark"] {{ --bg: #181A1F; --fg: #EAECEF; --card: #22252D; --border: #343944; --accent: #5FA8E6; }}
body {{ margin: 0; font-family: "Segoe UI", Arial, sans-serif; background: var(--bg); color: var(--fg); display: flex; flex-direction: column; min-height: 100vh; }}
nav {{ display: flex; justify-content: space-between; align-items: center; padding: 10px 20px; border-bottom: 1px solid var(--border); }}
button {{ background: var(--accent); color: #fff; border: 0; border-radius: 6px; padding: 6px 12px; cursor: pointer; margin: 0 4px; }}
main {{ flex: 1; display: flex; align-items: center; justify-content: center; padding: 20px; }}
section.slide {{ display: none; max-width: 980px; width: 100%; }}
section.slide.active {{ display: block; }}
.frame svg {{ width: 100%; height: auto; border-radius: 10px; box-shadow: 0 6px 24px rgba(0,0,0,0.08); }}
.notes {{ margin-top: 12px; padding: 10px 14px; background: var(--card); border: 1px solid var(--border); border-radius: 6px; }}
</style>
</head>
<body>
<nav>
  <strong>{title}</strong>
  <div>
    <button onclick="step(-1)">← Trước</button>
    <span id="counter">1 / {total}</span>
    <button onclick="step(1)">Sau →</button>
    <button onclick="document.documentElement.dataset.theme = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark'">Sáng/Tối</button>
  </div>
</nav>
<main>{sections}</main>
<script>
let cur = 0;
const slides = Array.from(document.querySelectorAll('section.slide'));
function show(i) {{
  if (!slides.length) return;
  cur = Math.max(0, Math.min(slides.length - 1, i));
  slides.forEach((s, idx) => s.classList.toggle('active', idx === cur));
  document.getElementById('counter').textContent = (cur + 1) + ' / ' + slides.length;
}}
function step(d) {{ show(cur + d); }}
window.addEventListener('keydown', e => {{ if (e.key === 'ArrowRight' || e.key === ' ') step(1); if (e.key === 'ArrowLeft') step(-1); }});
</script>
</body>
</html>
"#,
        title = xml_esc(title),
        total = total,
        sections = sections
    )
}
