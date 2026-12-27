//! Deterministic pure-Rust Office exporters: Excel (`.xlsx`), Word (`.docx`), and PowerPoint (`.pptx`).
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::io::{Cursor, Read, Write as _};

use docx_rs::{AlignmentType, Docx, Paragraph, Pic, Run, Table, TableCell, TableRow, WidthType};

use crate::DocError;
use crate::ast::{Block, DemenDocument, SheetBlock};
use crate::calc::{CellVal, EvaluatedDocument, col_to_letters};
use crate::interop::prose::{
    ProseChunk, RichSpan, format_inline_math_unicode, parse_paragraph_chunks,
};
use crate::parser::normalize_id;
use crate::render::{
    RenderTheme, chart::render_chart, diagram::render_diagram, math::render_math,
    normalize_asset_to_png, plot::render_plot, rasterize_svg_to_png_300dpi, xml_esc,
};
use crate::slides::{project_slides, resolve_inline_text};
use crate::storage::lookup_asset;

fn write_ooxml_zip(entries: BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, DocError> {
    let zip_err = |e: zip::result::ZipError| DocError::Zip(e.to_string());
    let io_err = |e: std::io::Error| DocError::Zip(e.to_string());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        writer.start_file(name, options).map_err(zip_err)?;
        writer.write_all(&data).map_err(io_err)?;
    }
    Ok(writer.finish().map_err(zip_err)?.into_inner())
}

fn normalize_docx_zip(bytes: Vec<u8>) -> Result<Vec<u8>, DocError> {
    let zip_err = |e: zip::result::ZipError| DocError::Zip(e.to_string());
    let io_err = |e: std::io::Error| DocError::Zip(e.to_string());
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(zip_err)?;
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut next_para_id = 0u32;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(zip_err)?;
        let name = file.name().to_owned();
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(file.compression())
            .last_modified_time(zip::DateTime::default());
        if file.is_dir() {
            out.add_directory(name, options).map_err(zip_err)?;
            continue;
        }
        let mut data = Vec::with_capacity(file.size() as usize);
        file.read_to_end(&mut data).map_err(io_err)?;
        if name.ends_with(".xml") {
            data = renumber_para_ids(&mut next_para_id, data);
        }
        out.start_file(name, options).map_err(zip_err)?;
        out.write_all(&data).map_err(io_err)?;
    }
    Ok(out.finish().map_err(zip_err)?.into_inner())
}

fn renumber_para_ids(next: &mut u32, xml: Vec<u8>) -> Vec<u8> {
    const KEY: &[u8] = b"w14:paraId=\"";
    let mut out = Vec::with_capacity(xml.len());
    let mut rest = xml.as_slice();
    while let Some(pos) = rest.windows(KEY.len()).position(|w| w == KEY) {
        let value_end = pos + KEY.len() + 8;
        if value_end > rest.len() {
            break;
        }
        out.extend_from_slice(&rest[..pos + KEY.len()]);
        *next += 1;
        out.extend_from_slice(format!("{:08X}", *next).as_bytes());
        rest = &rest[value_end..];
    }
    out.extend_from_slice(rest);
    out
}

fn collect_all_sheets(blocks: &[Block]) -> Vec<&SheetBlock> {
    let mut out = Vec::new();
    for b in blocks {
        match b {
            Block::Sheet(s) => out.push(s),
            Block::Slide(slide) => out.extend(collect_all_sheets(&slide.blocks)),
            _ => {}
        }
    }
    out
}

/// Exports all spreadsheets inside `doc` into a valid `.xlsx` workbook preserving live formulas.
pub fn export_xlsx(doc: &DemenDocument, eval: &EvaluatedDocument) -> Result<Vec<u8>, DocError> {
    let sheets = collect_all_sheets(&doc.blocks);
    if sheets.is_empty() {
        return Err(DocError::Render(
            "no sheets found in .demen document".into(),
        ));
    }

    // Build Excel-safe tab names and alias mapping (`tbl:q3` -> `q3`) so cross-sheet formulas stay valid.
    let mut tab_names = Vec::with_capacity(sheets.len());
    let mut alias_map: HashMap<String, String> = HashMap::new();
    for (idx, s) in sheets.iter().enumerate() {
        let candidate = sanitize_excel_tab(normalize_id(&s.id), idx + 1);
        alias_map.insert(s.id.clone(), candidate.clone());
        alias_map.insert(normalize_id(&s.id).to_owned(), candidate.clone());
        tab_names.push(candidate);
    }

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut overrides = String::new();
    let mut wb_sheets = String::new();
    let mut wb_rels = String::new();

    for (idx, sheet) in sheets.iter().enumerate() {
        let num = idx + 1;
        let ws_path = format!("xl/worksheets/sheet{num}.xml");
        let _ = writeln!(
            overrides,
            "  <Override PartName=\"/{ws_path}\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        );
        let _ = writeln!(
            wb_sheets,
            "    <sheet name=\"{}\" sheetId=\"{num}\" r:id=\"rId{num}\"/>",
            xml_esc(&tab_names[idx])
        );
        let _ = writeln!(
            wb_rels,
            "  <Relationship Id=\"rId{num}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{num}.xml\"/>"
        );

        let ev = eval.sheet(&sheet.id);
        let mut sheet_xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\n  <sheetData>\n",
        );

        // Header row (r = 1)
        let _ = writeln!(sheet_xml, "    <row r=\"1\">");
        for (ci, h) in sheet.headers.iter().enumerate() {
            let coord = format!("{}1", col_to_letters(ci));
            let _ = writeln!(
                sheet_xml,
                "      <c r=\"{coord}\" t=\"inlineStr\" s=\"1\"><is><t>{}</t></is></c>",
                xml_esc(h.raw.trim())
            );
        }
        sheet_xml.push_str("    </row>\n");

        // Data rows (r = 2..)
        for (ri, row) in sheet.rows.iter().enumerate() {
            let r_num = ri + 2;
            let _ = writeln!(sheet_xml, "    <row r=\"{r_num}\">");
            for (ci, cell) in row.iter().enumerate() {
                let coord = format!("{}{r_num}", col_to_letters(ci));
                let raw = cell.raw.trim();
                let val_opt = ev
                    .and_then(|s| s.rows.get(ri))
                    .and_then(|er| er.get(ci))
                    .map(|ec| &ec.value);

                if let Some(formula) = raw.strip_prefix('=') {
                    let rewritten = rewrite_formula_sheet_refs(formula.trim(), &alias_map);
                    match val_opt {
                        Some(CellVal::Number(n)) if n.is_finite() => {
                            let _ = writeln!(
                                sheet_xml,
                                "      <c r=\"{coord}\"><f>{}</f><v>{n}</v></c>",
                                xml_esc(&rewritten)
                            );
                        }
                        Some(CellVal::Bool(b)) => {
                            let _ = writeln!(
                                sheet_xml,
                                "      <c r=\"{coord}\" t=\"b\"><f>{}</f><v>{}</v></c>",
                                xml_esc(&rewritten),
                                if *b { 1 } else { 0 }
                            );
                        }
                        Some(CellVal::Text(t)) => {
                            let _ = writeln!(
                                sheet_xml,
                                "      <c r=\"{coord}\" t=\"str\"><f>{}</f><v>{}</v></c>",
                                xml_esc(&rewritten),
                                xml_esc(t)
                            );
                        }
                        _ => {
                            let _ = writeln!(
                                sheet_xml,
                                "      <c r=\"{coord}\"><f>{}</f></c>",
                                xml_esc(&rewritten)
                            );
                        }
                    }
                } else {
                    match val_opt {
                        Some(CellVal::Number(n)) if n.is_finite() => {
                            let _ = writeln!(sheet_xml, "      <c r=\"{coord}\"><v>{n}</v></c>");
                        }
                        Some(CellVal::Bool(b)) => {
                            let _ = writeln!(
                                sheet_xml,
                                "      <c r=\"{coord}\" t=\"b\"><v>{}</v></c>",
                                if *b { 1 } else { 0 }
                            );
                        }
                        _ => {
                            let _ = writeln!(
                                sheet_xml,
                                "      <c r=\"{coord}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
                                xml_esc(raw)
                            );
                        }
                    }
                }
            }
            sheet_xml.push_str("    </row>\n");
        }
        sheet_xml.push_str("  </sheetData>\n</worksheet>\n");
        files.insert(ws_path, sheet_xml.into_bytes());
    }

    let styles_rid = sheets.len() + 1;
    let _ = writeln!(
        wb_rels,
        "  <Relationship Id=\"rId{styles_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>"
    );

    files.insert(
        "[Content_Types].xml".into(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
  <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
  <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n\
  <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\n\
  <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\n\
{overrides}</Types>\n"
        )
        .into_bytes(),
    );
    files.insert(
        "_rels/.rels".into(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\n\
</Relationships>\n"
            .as_bytes()
            .to_vec(),
    );
    files.insert(
        "xl/workbook.xml".into(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\n\
  <sheets>\n{wb_sheets}  </sheets>\n\
</workbook>\n"
        )
        .into_bytes(),
    );
    files.insert(
        "xl/_rels/workbook.xml.rels".into(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
{wb_rels}</Relationships>\n"
        )
        .into_bytes(),
    );
    files.insert(
        "xl/styles.xml".into(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\n\
  <fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\n\
  <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills>\n\
  <borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\n\
  <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\n\
  <cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs>\n\
</styleSheet>\n"
            .as_bytes()
            .to_vec(),
    );

    write_ooxml_zip(files)
}

fn sanitize_excel_tab(raw: &str, idx: usize) -> String {
    let mut cleaned: String = raw
        .chars()
        .map(|c| match c {
            '\\' | '/' | '?' | '*' | '[' | ']' | ':' => '_',
            _ => c,
        })
        .collect();
    if cleaned.is_empty() {
        cleaned = format!("Sheet{idx}");
    }
    cleaned.chars().take(31).collect()
}

fn rewrite_formula_sheet_refs(formula: &str, alias_map: &HashMap<String, String>) -> String {
    let mut out = formula.to_owned();
    for (alias, tab) in alias_map {
        let needle = format!("{alias}!");
        let target = format!("{tab}!");
        if needle != target {
            out = out.replace(&needle, &target);
        }
    }
    out
}

/// Exports a `.demen` document to `.docx` including headings, resolved prose, tables,
/// and 300-DPI PNG images of math, charts, plots, and diagrams.
pub fn export_docx(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
) -> Result<Vec<u8>, DocError> {
    let empty = BTreeMap::new();
    export_docx_with_assets(doc, eval, theme, &empty)
}

/// Exports a `.demen` document with embedded ZIP binary assets to `.docx`.
pub fn export_docx_with_assets(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
    assets: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, DocError> {
    let mut docx = Docx::new();
    let title = doc
        .frontmatter
        .title
        .as_deref()
        .unwrap_or("Tài liệu .demen");

    docx = docx.add_paragraph(
        Paragraph::new()
            .style("Title")
            .add_run(Run::new().add_text(title)),
    );
    if let Some(author) = &doc.frontmatter.author {
        docx = docx.add_paragraph(
            Paragraph::new()
                .align(AlignmentType::Center)
                .add_run(Run::new().italic().add_text(author)),
        );
    }

    let mut next_pic_idx = 1usize;
    for block in &doc.blocks {
        match block {
            Block::Heading { level, inlines, .. } => {
                let text = resolve_inline_text(inlines, eval);
                let style = format!("Heading{}", (*level).clamp(1, 4));
                docx = docx.add_paragraph(
                    Paragraph::new()
                        .style(&style)
                        .add_run(Run::new().bold().add_text(&text)),
                );
            }
            Block::Paragraph { inlines, .. } => {
                for chunk in parse_paragraph_chunks(inlines, eval) {
                    match chunk {
                        ProseChunk::Paragraph(spans) => {
                            docx =
                                docx.add_paragraph(docx_paragraph_from_spans(&spans, None, false));
                        }
                        ProseChunk::BulletList(items) => {
                            for item in items {
                                docx = docx.add_paragraph(docx_paragraph_from_spans(
                                    &item,
                                    Some("• "),
                                    false,
                                ));
                            }
                        }
                        ProseChunk::OrderedList(items) => {
                            for (i, item) in items.into_iter().enumerate() {
                                let prefix = format!("{}. ", i + 1);
                                docx = docx.add_paragraph(docx_paragraph_from_spans(
                                    &item,
                                    Some(&prefix),
                                    false,
                                ));
                            }
                        }
                        ProseChunk::Blockquote(lines) => {
                            for line in lines {
                                docx = docx.add_paragraph(docx_paragraph_from_spans(
                                    &line,
                                    Some("│ "),
                                    true,
                                ));
                            }
                        }
                        ProseChunk::Image { alt, target } => {
                            if let Some((key, data)) = lookup_asset(assets, &target)
                                && let Ok((png, w, h)) = normalize_asset_to_png(key, data)
                            {
                                docx = add_png_image_to_docx(
                                    docx,
                                    png,
                                    w as f32,
                                    h as f32,
                                    &mut next_pic_idx,
                                );
                                if !alt.trim().is_empty() {
                                    docx = docx.add_paragraph(
                                        Paragraph::new()
                                            .align(AlignmentType::Center)
                                            .add_run(Run::new().italic().add_text(alt.trim())),
                                    );
                                }
                            } else {
                                let label = if alt.is_empty() { target } else { alt };
                                docx = docx.add_paragraph(Paragraph::new().add_run(
                                    Run::new().italic().add_text(format!("[Ảnh: {label}]")),
                                ));
                            }
                        }
                    }
                }
            }
            Block::Sheet(sheet) => {
                if let Some(ev) = eval.sheet(&sheet.id) {
                    if let Some(t) = &ev.title {
                        docx = docx
                            .add_paragraph(Paragraph::new().add_run(Run::new().bold().add_text(t)));
                    }
                    let mut rows = Vec::with_capacity(ev.rows.len() + 1);
                    let hdr_cells: Vec<TableCell> = ev
                        .headers
                        .iter()
                        .map(|h| {
                            TableCell::new().add_paragraph(
                                Paragraph::new().add_run(Run::new().bold().add_text(h.raw.trim())),
                            )
                        })
                        .collect();
                    rows.push(TableRow::new(hdr_cells));
                    for r in &ev.rows {
                        let cells: Vec<TableCell> = r
                            .iter()
                            .map(|c| {
                                let txt = if !c.formatted.is_empty() {
                                    &c.formatted
                                } else {
                                    &c.raw
                                };
                                TableCell::new().add_paragraph(
                                    Paragraph::new().add_run(Run::new().add_text(txt)),
                                )
                            })
                            .collect();
                        rows.push(TableRow::new(cells));
                    }
                    let tbl = Table::new(rows).width(9000, WidthType::Dxa);
                    docx = docx.add_table(tbl);
                }
            }
            Block::Chart(c) => {
                if let Ok(vis) = render_chart(c, eval, theme) {
                    docx = add_svg_image_to_docx(
                        docx,
                        &vis.svg,
                        vis.width,
                        vis.height,
                        &mut next_pic_idx,
                    )?;
                }
            }
            Block::Plot(p) => {
                if let Ok(vis) = render_plot(p, theme) {
                    docx = add_svg_image_to_docx(
                        docx,
                        &vis.svg,
                        vis.width,
                        vis.height,
                        &mut next_pic_idx,
                    )?;
                }
            }
            Block::Diagram(d) => {
                if let Ok(vis) = render_diagram(d, theme) {
                    docx = add_svg_image_to_docx(
                        docx,
                        &vis.svg,
                        vis.width,
                        vis.height,
                        &mut next_pic_idx,
                    )?;
                }
            }
            Block::MathDisplay { syntax, body, .. } => {
                if let Ok(vis) = render_math(body, *syntax, true, theme) {
                    docx = add_svg_image_to_docx(
                        docx,
                        &vis.svg,
                        vis.width,
                        vis.height,
                        &mut next_pic_idx,
                    )?;
                }
            }
            Block::CodeBlock { body, .. } => {
                docx = docx.add_paragraph(Paragraph::new().add_run(Run::new().add_text(body)));
            }
            Block::Slide(s) => {
                let label = format!("Slide: {}", s.title.as_deref().unwrap_or(&s.id));
                docx = docx
                    .add_paragraph(Paragraph::new().add_run(Run::new().italic().add_text(&label)));
            }
            Block::References(r) => {
                let heading = r.title.as_deref().unwrap_or("Tài liệu tham khảo");
                docx = docx.add_paragraph(
                    Paragraph::new()
                        .style("Heading2")
                        .add_run(Run::new().bold().add_text(heading)),
                );
                if !eval.citations.is_empty() {
                    for c in &eval.citations {
                        let line = format!("[{}] {}", c.number, c.text);
                        docx = docx
                            .add_paragraph(Paragraph::new().add_run(Run::new().add_text(&line)));
                    }
                } else {
                    for (idx, (_, text)) in r.entries.iter().enumerate() {
                        let line = format!("[{}] {text}", idx + 1);
                        docx = docx
                            .add_paragraph(Paragraph::new().add_run(Run::new().add_text(&line)));
                    }
                }
            }
            Block::ThematicBreak { .. } => {}
        }
    }

    if !eval.citations.is_empty() && !doc.blocks.iter().any(|b| matches!(b, Block::References(_))) {
        docx = docx.add_paragraph(
            Paragraph::new()
                .style("Heading2")
                .add_run(Run::new().bold().add_text("Tài liệu tham khảo")),
        );
        for c in &eval.citations {
            let line = format!("[{}] {}", c.number, c.text);
            docx = docx.add_paragraph(Paragraph::new().add_run(Run::new().add_text(&line)));
        }
    }

    let mut buf = Cursor::new(Vec::new());
    docx.build()
        .pack(&mut buf)
        .map_err(|e| DocError::Render(format!("docx pack: {e}")))?;
    normalize_docx_zip(buf.into_inner())
}

fn docx_paragraph_from_spans(
    spans: &[RichSpan],
    prefix: Option<&str>,
    force_italic: bool,
) -> Paragraph {
    let mut p = Paragraph::new();
    if let Some(pre) = prefix {
        let mut r = Run::new().add_text(pre);
        if force_italic {
            r = r.italic();
        }
        p = p.add_run(r);
    }
    for span in spans {
        let run = match span {
            RichSpan::Plain(t) => {
                let r = Run::new().add_text(t);
                if force_italic { r.italic() } else { r }
            }
            RichSpan::Bold(t) => {
                let r = Run::new().bold().add_text(t);
                if force_italic { r.italic() } else { r }
            }
            RichSpan::Italic(t) => Run::new().italic().add_text(t),
            RichSpan::BoldItalic(t) => Run::new().bold().italic().add_text(t),
            RichSpan::Code(t) => Run::new().add_text(t),
            RichSpan::Link { label, .. } => {
                let r = Run::new().add_text(label);
                if force_italic { r.italic() } else { r }
            }
            RichSpan::MathInline(m) => Run::new().italic().add_text(format_inline_math_unicode(m)),
        };
        p = p.add_run(run);
    }
    p
}

fn add_png_image_to_docx(
    docx: Docx,
    png: Vec<u8>,
    logical_w: f32,
    logical_h: f32,
    next_pic_idx: &mut usize,
) -> Docx {
    let max_w = 520.0f32;
    let scale = if logical_w > max_w {
        max_w / logical_w
    } else {
        1.0
    };
    let disp_w = (logical_w * scale).round().max(16.0) as u32;
    let disp_h = (logical_h * scale).round().max(16.0) as u32;
    let mut pic = Pic::new_with_dimensions(png, disp_w, disp_h);
    pic.id = format!("rIdImage{}", *next_pic_idx);
    *next_pic_idx += 1;
    docx.add_paragraph(
        Paragraph::new()
            .align(AlignmentType::Center)
            .add_run(Run::new().add_image(pic)),
    )
}

fn add_svg_image_to_docx(
    docx: Docx,
    svg: &str,
    logical_w: f32,
    logical_h: f32,
    next_pic_idx: &mut usize,
) -> Result<Docx, DocError> {
    let png = rasterize_svg_to_png_300dpi(svg)?;
    Ok(add_png_image_to_docx(
        docx,
        png,
        logical_w,
        logical_h,
        next_pic_idx,
    ))
}

/// Exports projected `.demen` slides into a 16:9 OOXML `.pptx` deck with editable text shapes,
/// native PowerPoint tables, 300-DPI PNG visuals, and real speaker notes slides.
pub fn export_pptx(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
) -> Result<Vec<u8>, DocError> {
    let empty = BTreeMap::new();
    export_pptx_with_assets(doc, eval, theme, &empty)
}

/// Exports projected `.demen` slides with embedded ZIP binary assets into a 16:9 OOXML `.pptx` deck.
pub fn export_pptx_with_assets(
    doc: &DemenDocument,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
    assets: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, DocError> {
    let slides = project_slides(doc, eval);
    if slides.is_empty() {
        return Err(DocError::Render("no slides to export to PPTX".into()));
    }

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut content_overrides = String::new();
    let mut pres_sld_ids = String::new();
    let mut pres_rels = String::new();
    let mut next_media_id = 1usize;
    let mut next_notes_id = 1usize;

    pres_rels.push_str(
        "  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>\n",
    );

    for (idx, slide) in slides.iter().enumerate() {
        let slide_num = idx + 1;
        let slide_path = format!("ppt/slides/slide{slide_num}.xml");
        let rel_id = format!("rId{}", idx + 2);
        let _ = writeln!(
            pres_sld_ids,
            "    <p:sldId id=\"{}\" r:id=\"{rel_id}\"/>",
            256 + idx
        );
        let _ = writeln!(
            pres_rels,
            "  <Relationship Id=\"{rel_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{slide_num}.xml\"/>"
        );
        let _ = writeln!(
            content_overrides,
            "  <Override PartName=\"/{slide_path}\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        );

        let mut slide_rels = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\n",
        );
        let mut next_sld_rid = 2usize;
        let mut shapes_xml = String::new();

        // Title shape
        let _ = writeln!(
            shapes_xml,
            "      <p:sp>\n        <p:nvSpPr><p:cNvPr id=\"2\" name=\"Title\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr>\n        <p:spPr><a:xfrm><a:off x=\"609600\" y=\"320000\"/><a:ext cx=\"10972800\" cy=\"720000\"/></a:xfrm></p:spPr>\n        <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"vi-VN\" sz=\"2600\" b=\"1\"/><a:t>{}</a:t></a:r></a:p></p:txBody>\n      </p:sp>",
            xml_esc(&slide.title)
        );

        // Partition bullets vs tables vs visuals/embedded images
        let mut bullets: Vec<Vec<RichSpan>> = Vec::new();
        let mut sheet_ids: Vec<String> = Vec::new();
        let mut media_pngs: Vec<Vec<u8>> = Vec::new();

        for b in &slide.blocks {
            match b {
                Block::Heading { level, inlines, .. } if *level > 2 => {
                    bullets.push(vec![RichSpan::Bold(resolve_inline_text(inlines, eval))]);
                }
                Block::Paragraph { inlines, .. } => {
                    for chunk in parse_paragraph_chunks(inlines, eval) {
                        match chunk {
                            ProseChunk::Paragraph(spans) => bullets.push(spans),
                            ProseChunk::BulletList(items)
                            | ProseChunk::OrderedList(items)
                            | ProseChunk::Blockquote(items) => bullets.extend(items),
                            ProseChunk::Image { target, .. } => {
                                if let Some((key, data)) = lookup_asset(assets, &target)
                                    && let Ok((png, _, _)) = normalize_asset_to_png(key, data)
                                {
                                    media_pngs.push(png);
                                }
                            }
                        }
                    }
                }
                Block::Sheet(s) => sheet_ids.push(s.id.clone()),
                Block::Chart(c) => {
                    if let Ok(vis) = render_chart(c, eval, theme)
                        && let Ok(png) = rasterize_svg_to_png_300dpi(&vis.svg)
                    {
                        media_pngs.push(png);
                    }
                }
                Block::Plot(p) => {
                    if let Ok(vis) = render_plot(p, theme)
                        && let Ok(png) = rasterize_svg_to_png_300dpi(&vis.svg)
                    {
                        media_pngs.push(png);
                    }
                }
                Block::Diagram(d) => {
                    if let Ok(vis) = render_diagram(d, theme)
                        && let Ok(png) = rasterize_svg_to_png_300dpi(&vis.svg)
                    {
                        media_pngs.push(png);
                    }
                }
                Block::MathDisplay { syntax, body, .. } => {
                    if let Ok(vis) = render_math(body, *syntax, true, theme)
                        && let Ok(png) = rasterize_svg_to_png_300dpi(&vis.svg)
                    {
                        media_pngs.push(png);
                    }
                }
                _ => {}
            }
        }

        let has_right = !sheet_ids.is_empty() || !media_pngs.is_empty();
        if !bullets.is_empty() {
            let body_cx = if has_right { 5_300_000 } else { 10_972_800 };
            let mut paras = String::new();
            for spans in &bullets {
                paras.push_str("<a:p>");
                for span in spans {
                    let (text, bold, italic) = match span {
                        RichSpan::Plain(t) => (t.as_str(), false, false),
                        RichSpan::Bold(t) => (t.as_str(), true, false),
                        RichSpan::Italic(t) => (t.as_str(), false, true),
                        RichSpan::BoldItalic(t) => (t.as_str(), true, true),
                        RichSpan::Code(t) => (t.as_str(), false, false),
                        RichSpan::Link { label, .. } => (label.as_str(), false, false),
                        RichSpan::MathInline(_) => ("", false, true),
                    };
                    let owned_math;
                    let rendered = if let RichSpan::MathInline(m) = span {
                        owned_math = format_inline_math_unicode(m);
                        owned_math.as_str()
                    } else {
                        text
                    };
                    let b_attr = if bold { " b=\"1\"" } else { "" };
                    let i_attr = if italic { " i=\"1\"" } else { "" };
                    let _ = write!(
                        paras,
                        "<a:r><a:rPr lang=\"vi-VN\" sz=\"1700\"{b_attr}{i_attr}/><a:t>{}</a:t></a:r>",
                        xml_esc(rendered)
                    );
                }
                paras.push_str("</a:p>");
            }
            let _ = writeln!(
                shapes_xml,
                "      <p:sp>\n        <p:nvSpPr><p:cNvPr id=\"3\" name=\"Body\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph idx=\"1\"/></p:nvPr></p:nvSpPr>\n        <p:spPr><a:xfrm><a:off x=\"609600\" y=\"1220000\"/><a:ext cx=\"{body_cx}\" cy=\"4900000\"/></a:xfrm></p:spPr>\n        <p:txBody><a:bodyPr wrap=\"square\"/><a:lstStyle/>{paras}</p:txBody>\n      </p:sp>"
            );
        }

        let right_x = if bullets.is_empty() {
            609_600
        } else {
            6_200_000
        };
        let right_cx = if bullets.is_empty() {
            10_972_800
        } else {
            5_382_400
        };
        let mut shape_id = 4usize;

        for sid in &sheet_ids {
            if let Some(ev) = eval.sheet(sid) {
                let tbl_xml = pptx_table_xml(ev, shape_id, right_x, 1_220_000, right_cx, 2_300_000);
                shapes_xml.push_str(&tbl_xml);
                shape_id += 1;
            }
        }

        let pic_count = media_pngs.len().min(2);
        let top_y = if sheet_ids.is_empty() {
            1_220_000i64
        } else {
            3_650_000i64
        };
        let avail_h = if sheet_ids.is_empty() {
            4_600_000i64
        } else {
            2_450_000i64
        };
        let gap_y = 140_000i64;
        let slot_h = if pic_count <= 1 {
            avail_h
        } else {
            (avail_h - gap_y * (pic_count as i64 - 1)) / pic_count as i64
        };

        for (vi, png) in media_pngs.into_iter().take(2).enumerate() {
            let media_name = format!("image{next_media_id}.png");
            let media_path = format!("ppt/media/{media_name}");
            next_media_id += 1;
            files.insert(media_path, png);

            let rid = format!("rId{next_sld_rid}");
            next_sld_rid += 1;
            let _ = writeln!(
                slide_rels,
                "  <Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{media_name}\"/>"
            );

            let pic_y = top_y + vi as i64 * (slot_h + gap_y);
            let _ = writeln!(
                shapes_xml,
                "      <p:pic>\n        <p:nvPicPr><p:cNvPr id=\"{shape_id}\" name=\"Visual\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>\n        <p:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\n        <p:spPr><a:xfrm><a:off x=\"{right_x}\" y=\"{pic_y}\"/><a:ext cx=\"{right_cx}\" cy=\"{slot_h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\n      </p:pic>"
            );
            shape_id += 1;
        }

        if let Some(notes_text) = &slide.notes {
            let notes_num = next_notes_id;
            next_notes_id += 1;
            let notes_path = format!("ppt/notesSlides/notesSlide{notes_num}.xml");
            let rid = format!("rId{next_sld_rid}");
            let _ = writeln!(
                slide_rels,
                "  <Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide{notes_num}.xml\"/>"
            );
            let _ = writeln!(
                content_overrides,
                "  <Override PartName=\"/{notes_path}\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>"
            );
            files.insert(notes_path, pptx_notes_xml(notes_text).into_bytes());
            files.insert(
                format!("ppt/notesSlides/_rels/notesSlide{notes_num}.xml.rels"),
                format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"../slides/slide{slide_num}.xml\"/>\n</Relationships>\n"
                )
                .into_bytes(),
            );
        }

        slide_rels.push_str("</Relationships>\n");
        files.insert(
            format!("ppt/slides/_rels/slide{slide_num}.xml.rels"),
            slide_rels.into_bytes(),
        );
        files.insert(
            slide_path,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:cSld>\n    <p:spTree>\n\
      <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\n\
      <p:grpSpPr/>\n{shapes_xml}    </p:spTree>\n  </p:cSld>\n\
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>\n</p:sld>\n"
            )
            .into_bytes(),
        );
    }

    let png_default = if next_media_id > 1 {
        "  <Default Extension=\"png\" ContentType=\"image/png\"/>\n"
    } else {
        ""
    };

    files.insert(
        "[Content_Types].xml".into(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
  <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
  <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n\
{png_default}  <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\n\
  <Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>\n\
  <Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/>\n\
  <Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>\n\
{content_overrides}</Types>\n"
        )
        .into_bytes(),
    );
    files.insert(
        "_rels/.rels".into(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>\n\
</Relationships>\n"
            .as_bytes()
            .to_vec(),
    );
    files.insert(
        "ppt/presentation.xml".into(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\n\
  <p:sldIdLst>\n{pres_sld_ids}  </p:sldIdLst>\n\
  <p:sldSz cx=\"12192000\" cy=\"6858000\"/>\n\
  <p:notesSz cx=\"6858000\" cy=\"9144000\"/>\n\
</p:presentation>\n"
        )
        .into_bytes(),
    );
    files.insert(
        "ppt/_rels/presentation.xml.rels".into(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
{pres_rels}</Relationships>\n"
        )
        .into_bytes(),
    );
    files.insert(
        "ppt/slideMasters/slideMaster1.xml".into(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:sldMaster xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>\n\
  <p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>\n\
  <p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst>\n\
</p:sldMaster>\n"
            .as_bytes()
            .to_vec(),
    );
    files.insert(
        "ppt/slideMasters/_rels/slideMaster1.xml.rels".into(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\n\
  <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"../theme/theme1.xml\"/>\n\
</Relationships>\n"
            .as_bytes()
            .to_vec(),
    );
    files.insert(
        "ppt/slideLayouts/slideLayout1.xml".into(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:sldLayout xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" type=\"titleAndObj\">\n\
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>\n\
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>\n\
</p:sldLayout>\n"
            .as_bytes()
            .to_vec(),
    );
    files.insert(
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels".into(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/>\n\
</Relationships>\n"
            .as_bytes()
            .to_vec(),
    );
    files.insert(
        "ppt/theme/theme1.xml".into(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Demen\">\n\
  <a:themeElements>\n\
    <a:clrScheme name=\"Demen\"><a:dk1><a:srgbClr val=\"1F242D\"/></a:dk1><a:lt1><a:srgbClr val=\"FFFFFF\"/></a:lt1><a:dk2><a:srgbClr val=\"254E70\"/></a:dk2><a:lt2><a:srgbClr val=\"FAF8F4\"/></a:lt2><a:accent1><a:srgbClr val=\"254E70\"/></a:accent1><a:accent2><a:srgbClr val=\"D96B27\"/></a:accent2><a:accent3><a:srgbClr val=\"2E7D5B\"/></a:accent3><a:accent4><a:srgbClr val=\"8A4B9E\"/></a:accent4><a:accent5><a:srgbClr val=\"C0392B\"/></a:accent5><a:accent6><a:srgbClr val=\"1F8A9C\"/></a:accent6><a:hlink><a:srgbClr val=\"254E70\"/></a:hlink><a:folHlink><a:srgbClr val=\"5A6475\"/></a:folHlink></a:clrScheme>\n\
    <a:fontScheme name=\"Demen\"><a:majorFont><a:latin typeface=\"Segoe UI\"/></a:majorFont><a:minorFont><a:latin typeface=\"Segoe UI\"/></a:minorFont></a:fontScheme>\n\
    <a:fmtScheme name=\"Demen\"><a:fillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme>\n\
  </a:themeElements>\n</a:theme>\n"
            .as_bytes()
            .to_vec(),
    );

    write_ooxml_zip(files)
}

fn pptx_table_xml(
    ev: &crate::calc::EvaluatedSheet,
    shape_id: usize,
    x: i64,
    y: i64,
    cx: i64,
    cy: i64,
) -> String {
    let cols = ev.headers.len().max(1);
    let col_w = cx / cols as i64;
    let mut grid_cols = String::new();
    for _ in 0..cols {
        let _ = write!(grid_cols, "<a:gridCol w=\"{col_w}\"/>");
    }

    let mut rows_xml = String::from("<a:tr h=\"370840\">");
    for h in &ev.headers {
        let _ = write!(
            rows_xml,
            "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr sz=\"1200\" b=\"1\"/><a:t>{}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>",
            xml_esc(h.raw.trim())
        );
    }
    rows_xml.push_str("</a:tr>");

    for row in &ev.rows {
        rows_xml.push_str("<a:tr h=\"340000\">");
        for c in row {
            let txt = if !c.formatted.is_empty() {
                &c.formatted
            } else {
                &c.raw
            };
            let _ = write!(
                rows_xml,
                "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr sz=\"1100\"/><a:t>{}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>",
                xml_esc(txt.trim())
            );
        }
        rows_xml.push_str("</a:tr>");
    }

    format!(
        "      <p:graphicFrame>\n\
        <p:nvGraphicFramePr><p:cNvPr id=\"{shape_id}\" name=\"Table\"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>\n\
        <p:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></p:xfrm>\n\
        <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr firstRow=\"1\" bandRow=\"1\"/><a:tblGrid>{grid_cols}</a:tblGrid>{rows_xml}</a:tbl></a:graphicData></a:graphic>\n\
      </p:graphicFrame>\n"
    )
}

fn pptx_notes_xml(notes: &str) -> String {
    let mut paras = String::new();
    for line in notes.lines() {
        let _ = write!(
            paras,
            "<a:p><a:r><a:rPr lang=\"vi-VN\"/><a:t>{}</a:t></a:r></a:p>",
            xml_esc(line)
        );
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:notes xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:cSld><p:spTree>\n\
    <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\n\
    <p:grpSpPr/>\n\
    <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Notes\"/><p:cNvSpPr/><p:nvPr><p:ph type=\"body\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{paras}</p:txBody></p:sp>\n\
  </p:spTree></p:cSld>\n</p:notes>\n"
    )
}
