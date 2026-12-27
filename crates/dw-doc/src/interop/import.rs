//! Importers converting `.csv`, `.tsv`, `.xlsx`, `.docx`, `.pptx` (and `.demen`/`.md`)
//! into `.demen` source text, reusing zip-slip guards from [`crate::storage`].
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::DocError;
use crate::calc::parse_cell_coord;
use crate::interop::clipboard::format_rows_as_sheet;
use crate::storage::{
    DemenContainer, MAX_ENTRY_BYTES, StorageMode, add_asset, open_file, validate_entry_path,
};

/// Imports a file on disk into a [`DemenContainer`] (preserving embedded `.docx`/`.pptx` images).
pub fn import_file_to_container(path: &Path) -> Result<DemenContainer, DocError> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Tài liệu nhập")
        .to_owned();

    match ext.as_str() {
        "demen" => open_file(path),
        "md" | "txt" => {
            let source = fs::read_to_string(path).map_err(|source| DocError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            Ok(DemenContainer::from_source(source))
        }
        "csv" | "tsv" => {
            let text = fs::read_to_string(path).map_err(|source| DocError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            Ok(DemenContainer::from_source(import_csv_to_demen(
                &text, &title,
            )))
        }
        "xlsx" => {
            let bytes = fs::read(path).map_err(|source| DocError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            Ok(DemenContainer::from_source(import_xlsx_bytes_to_demen(
                &bytes, &title,
            )?))
        }
        "docx" => {
            let bytes = fs::read(path).map_err(|source| DocError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            import_docx_bytes_to_container(&bytes, &title)
        }
        "pptx" => {
            let bytes = fs::read(path).map_err(|source| DocError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            import_pptx_bytes_to_container(&bytes, &title)
        }
        other => Err(DocError::InvalidContainer(format!(
            "unsupported import extension `.{other}`"
        ))),
    }
}

/// Imports a file on disk into `.demen` Markdown source based on its extension.
pub fn import_file_to_demen(path: &Path) -> Result<String, DocError> {
    Ok(import_file_to_container(path)?.source)
}

/// Parses RFC-4180 CSV or TSV into a `.demen` document containing a live `sheet` block.
pub fn import_csv_to_demen(csv: &str, title: &str) -> String {
    let delim = detect_delimiter(csv);
    let rows = parse_delimited_records(csv, delim);
    let escaped_title = title.replace('"', "\\\"");
    let mut out = format!(
        "---\ndemen: 1\ntitle: \"{escaped_title}\"\nlocale: vi-VN\nstorage: auto\n---\n\n# {title}\n\n"
    );
    if !rows.is_empty() {
        out.push_str(&format_rows_as_sheet("data", &rows));
        out.push('\n');
    }
    out
}

fn detect_delimiter(input: &str) -> char {
    let first_line = input.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let tabs = count_unquoted(first_line, '\t');
    let semis = count_unquoted(first_line, ';');
    let commas = count_unquoted(first_line, ',');
    if tabs > 0 && tabs >= commas && tabs >= semis {
        '\t'
    } else if semis > commas {
        ';'
    } else {
        ','
    }
}

fn count_unquoted(line: &str, target: char) -> usize {
    let mut in_q = false;
    let mut count = 0usize;
    for ch in line.chars() {
        if ch == '"' {
            in_q = !in_q;
        } else if !in_q && ch == target {
            count += 1;
        }
    }
    count
}

fn parse_delimited_records(input: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut cur_row = Vec::new();
    let mut cur_field = String::new();
    let mut in_quotes = false;
    let mut chars = input.trim_start_matches('\u{FEFF}').chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur_field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur_field.push(ch);
            }
            continue;
        }

        if ch == '"' && cur_field.is_empty() {
            in_quotes = true;
        } else if ch == delim {
            cur_row.push(std::mem::take(&mut cur_field).trim().to_owned());
        } else if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            cur_row.push(std::mem::take(&mut cur_field).trim().to_owned());
            if cur_row.iter().any(|c| !c.is_empty()) {
                rows.push(std::mem::take(&mut cur_row));
            } else {
                cur_row.clear();
            }
        } else if ch == '\n' {
            cur_row.push(std::mem::take(&mut cur_field).trim().to_owned());
            if cur_row.iter().any(|c| !c.is_empty()) {
                rows.push(std::mem::take(&mut cur_row));
            } else {
                cur_row.clear();
            }
        } else {
            cur_field.push(ch);
        }
    }

    if !cur_field.is_empty() || !cur_row.is_empty() {
        cur_row.push(cur_field.trim().to_owned());
        if cur_row.iter().any(|c| !c.is_empty()) {
            rows.push(cur_row);
        }
    }
    rows
}

fn read_zip_entries(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, DocError> {
    let zip_err = |e: zip::result::ZipError| DocError::Zip(e.to_string());
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(zip_err)?;
    let mut entries = BTreeMap::new();
    for idx in 0..archive.len() {
        let file = archive.by_index(idx).map_err(zip_err)?;
        let name = validate_entry_path(file.name())?;
        if file.is_dir() {
            continue;
        }
        if file.size() > MAX_ENTRY_BYTES {
            return Err(DocError::InvalidContainer(format!(
                "zip entry `{name}` exceeds max size"
            )));
        }
        let mut buf = Vec::new();
        file.take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| DocError::InvalidContainer(format!("read `{name}`: {e}")))?;
        if buf.len() as u64 > MAX_ENTRY_BYTES {
            return Err(DocError::InvalidContainer(format!(
                "zip entry `{name}` exceeds max size"
            )));
        }
        entries.insert(name, buf);
    }
    Ok(entries)
}

/// Imports an `.xlsx` workbook (worksheets + Excel formulas + shared strings) into `.demen`.
pub fn import_xlsx_bytes_to_demen(bytes: &[u8], title: &str) -> Result<String, DocError> {
    let entries = read_zip_entries(bytes)?;
    let shared = entries
        .get("xl/sharedStrings.xml")
        .map(|b| parse_shared_strings(&String::from_utf8_lossy(b)))
        .transpose()?
        .unwrap_or_default();

    let rels = entries
        .get("xl/_rels/workbook.xml.rels")
        .map(|b| parse_rels(&String::from_utf8_lossy(b)))
        .transpose()?
        .unwrap_or_default();

    let mut sheets: Vec<(String, String)> = Vec::new();
    if let Some(wb_bytes) = entries.get("xl/workbook.xml") {
        let wb_sheets = parse_workbook_sheets(&String::from_utf8_lossy(wb_bytes))?;
        for (name, rid) in wb_sheets {
            if let Some(target) = rels.get(&rid) {
                let normalized = normalize_ooxml_target("xl", target);
                sheets.push((name, normalized));
            }
        }
    }
    if sheets.is_empty() {
        let mut fallback: Vec<(usize, String)> = entries
            .keys()
            .filter(|k| k.starts_with("xl/worksheets/sheet") && k.ends_with(".xml"))
            .map(|k| (trailing_number(k).unwrap_or(0), k.clone()))
            .collect();
        fallback.sort_by_key(|(n, _)| *n);
        for (idx, path) in fallback {
            sheets.push((format!("sheet{idx}"), path));
        }
    }

    if sheets.is_empty() {
        return Err(DocError::InvalidContainer(
            "no worksheets found in .xlsx".into(),
        ));
    }

    let escaped_title = title.replace('"', "\\\"");
    let mut out = format!(
        "---\ndemen: 1\ntitle: \"{escaped_title}\"\nlocale: vi-VN\nstorage: auto\n---\n\n# {title}\n\n"
    );

    for (idx, (sheet_name, ws_path)) in sheets.iter().enumerate() {
        let Some(ws_bytes) = entries.get(ws_path) else {
            continue;
        };
        let rows = parse_worksheet_rows(&String::from_utf8_lossy(ws_bytes), &shared)?;
        if rows.is_empty() {
            continue;
        }
        let slug = slugify_id(sheet_name, idx + 1);
        let _ = writeln!(out, "## {sheet_name}\n");
        out.push_str(&format_rows_as_sheet(&slug, &rows));
        out.push_str("\n\n");
    }

    Ok(out.trim_end().to_owned() + "\n")
}

fn parse_shared_strings(xml: &str) -> Result<Vec<String>, DocError> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut strings = Vec::new();
    let mut in_si = false;
    let mut in_t = false;
    let mut cur = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"si" => {
                    in_si = true;
                    cur.clear();
                }
                b"t" if in_si => in_t = true,
                _ => {}
            },
            Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == b"si" {
                    strings.push(String::new());
                }
            }
            Ok(Event::Text(t)) if in_si && in_t => {
                let s = t
                    .decode()
                    .map_err(|e| DocError::InvalidContainer(e.to_string()))?;
                cur.push_str(&unescape_xml(&s));
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"t" => in_t = false,
                b"si" => {
                    in_si = false;
                    strings.push(std::mem::take(&mut cur));
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(DocError::InvalidContainer(e.to_string())),
            _ => {}
        }
        buf.clear();
    }
    Ok(strings)
}

fn parse_rels(xml: &str) -> Result<HashMap<String, String>, DocError> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut map = HashMap::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                if e.local_name().as_ref() == b"Relationship" {
                    let mut id = None;
                    let mut target = None;
                    for attr in e.attributes().flatten() {
                        let key = attr.key.local_name();
                        let val = attr
                            .unescape_value()
                            .map(|c| c.into_owned())
                            .unwrap_or_default();
                        match key.as_ref() {
                            b"Id" => id = Some(val),
                            b"Target" => target = Some(val),
                            _ => {}
                        }
                    }
                    if let (Some(i), Some(t)) = (id, target) {
                        map.insert(i, t);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(DocError::InvalidContainer(e.to_string())),
            _ => {}
        }
        buf.clear();
    }
    Ok(map)
}

fn parse_workbook_sheets(xml: &str) -> Result<Vec<(String, String)>, DocError> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                if e.local_name().as_ref() == b"sheet" {
                    let mut name = None;
                    let mut rid = None;
                    for attr in e.attributes().flatten() {
                        let key = attr.key.local_name();
                        let val = attr
                            .unescape_value()
                            .map(|c| c.into_owned())
                            .unwrap_or_default();
                        match key.as_ref() {
                            b"name" => name = Some(val),
                            b"id" => rid = Some(val),
                            _ => {}
                        }
                    }
                    if let (Some(n), Some(r)) = (name, rid) {
                        out.push((n, r));
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(DocError::InvalidContainer(e.to_string())),
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

fn parse_worksheet_rows(xml: &str, shared: &[String]) -> Result<Vec<Vec<String>>, DocError> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();

    let mut sparse: BTreeMap<(usize, usize), String> = BTreeMap::new();
    let mut cur_row_idx = 0usize;
    let mut next_col = 0usize;
    let mut cur_cell: Option<(usize, usize, String)> = None;
    let mut cur_formula = String::new();
    let mut cur_val = String::new();
    let mut cur_inline = String::new();
    let mut active_tag: Option<&'static str> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"row" => {
                    cur_row_idx += 1;
                    next_col = 0;
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"r"
                            && let Ok(v) = attr.unescape_value()
                            && let Ok(n) = v.parse::<usize>()
                        {
                            cur_row_idx = n;
                        }
                    }
                }
                b"c" => {
                    let mut coord = None;
                    let mut ctype = String::new();
                    for attr in e.attributes().flatten() {
                        let k = attr.key.local_name();
                        let v = attr
                            .unescape_value()
                            .map(|c| c.into_owned())
                            .unwrap_or_default();
                        match k.as_ref() {
                            b"r" => coord = parse_cell_coord(&v),
                            b"t" => ctype = v,
                            _ => {}
                        }
                    }
                    let (r, c) = coord.unwrap_or((cur_row_idx, next_col));
                    next_col = c + 1;
                    cur_cell = Some((r, c, ctype));
                    cur_formula.clear();
                    cur_val.clear();
                    cur_inline.clear();
                }
                b"f" if cur_cell.is_some() => active_tag = Some("f"),
                b"v" if cur_cell.is_some() => active_tag = Some("v"),
                b"t" if cur_cell.is_some() => active_tag = Some("t"),
                _ => {}
            },
            Ok(Event::Text(t)) => {
                if let Some(tag) = active_tag {
                    let s = t
                        .decode()
                        .map_err(|e| DocError::InvalidContainer(e.to_string()))?;
                    let txt = unescape_xml(&s);
                    match tag {
                        "f" => cur_formula.push_str(&txt),
                        "v" => cur_val.push_str(&txt),
                        "t" => cur_inline.push_str(&txt),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"f" | b"v" | b"t" => active_tag = None,
                b"c" => {
                    if let Some((r, c, ctype)) = cur_cell.take() {
                        let value = if !cur_formula.trim().is_empty() {
                            let f = cur_formula.trim();
                            if f.starts_with('=') {
                                f.to_owned()
                            } else {
                                format!("={f}")
                            }
                        } else if ctype == "s" {
                            cur_val
                                .trim()
                                .parse::<usize>()
                                .ok()
                                .and_then(|idx| shared.get(idx).cloned())
                                .unwrap_or_default()
                        } else if ctype == "inlineStr" {
                            cur_inline.trim().to_owned()
                        } else if ctype == "b" {
                            if cur_val.trim() == "1" {
                                "TRUE".to_owned()
                            } else {
                                "FALSE".to_owned()
                            }
                        } else {
                            cur_val.trim().to_owned()
                        };
                        if !value.is_empty() {
                            sparse.insert((r, c), value);
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(DocError::InvalidContainer(e.to_string())),
            _ => {}
        }
        buf.clear();
    }

    if sparse.is_empty() {
        return Ok(Vec::new());
    }
    let min_row = sparse.keys().map(|(r, _)| *r).min().unwrap_or(1);
    let max_row = sparse.keys().map(|(r, _)| *r).max().unwrap_or(1);
    let max_col = sparse.keys().map(|(_, c)| *c).max().unwrap_or(0);

    let mut rows = Vec::new();
    for r in min_row..=max_row {
        let mut row = Vec::with_capacity(max_col + 1);
        for c in 0..=max_col {
            row.push(sparse.get(&(r, c)).cloned().unwrap_or_default());
        }
        if row.iter().any(|x| !x.is_empty()) {
            rows.push(row);
        }
    }
    Ok(rows)
}

/// Imports a `.docx` file (headings, prose runs, tables, and embedded images) into `.demen` Markdown source.
pub fn import_docx_bytes_to_demen(bytes: &[u8], title: &str) -> Result<String, DocError> {
    Ok(import_docx_bytes_to_container(bytes, title)?.source)
}

/// Imports a `.docx` file into a [`DemenContainer`], extracting `word/media/*` images into `assets/`.
pub fn import_docx_bytes_to_container(
    bytes: &[u8],
    title: &str,
) -> Result<DemenContainer, DocError> {
    let entries = read_zip_entries(bytes)?;
    let doc_bytes = entries
        .get("word/document.xml")
        .ok_or_else(|| DocError::InvalidContainer("missing word/document.xml in .docx".into()))?;
    let doc_rels = entries
        .get("word/_rels/document.xml.rels")
        .and_then(|rb| parse_rels(&String::from_utf8_lossy(rb)).ok())
        .unwrap_or_default();
    let xml = String::from_utf8_lossy(doc_bytes);

    let mut reader = Reader::from_str(&xml);
    let mut buf = Vec::new();
    let mut body_parts: Vec<String> = Vec::new();
    let mut assets: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut rid_to_asset: HashMap<String, String> = HashMap::new();
    let mut table_count = 0usize;

    let mut in_tbl = false;
    let mut cur_table: Vec<Vec<String>> = Vec::new();
    let mut cur_tr: Vec<String> = Vec::new();
    let mut in_tc = false;
    let mut cell_text = String::new();

    let mut in_p = false;
    let mut p_style = String::new();
    let mut p_text = String::new();
    let mut p_images: Vec<String> = Vec::new();
    let mut in_run = false;
    let mut run_bold = false;
    let mut run_italic = false;
    let mut run_text = String::new();
    let mut in_t = false;

    let mut maybe_capture_image = |e: &quick_xml::events::BytesStart<'_>,
                                   p_images: &mut Vec<String>| {
        let local = e.local_name();
        let target_attr: &[u8] = match local.as_ref() {
            b"blip" => b"embed",
            b"imagedata" => b"id",
            _ => return,
        };
        for attr in e.attributes().flatten() {
            if attr.key.local_name().as_ref() == target_attr
                && let Ok(rid) = attr.unescape_value()
            {
                let rid = rid.into_owned();
                if let Some(existing) = rid_to_asset.get(&rid) {
                    p_images.push(existing.clone());
                } else if let Some(rel_target) = doc_rels.get(&rid) {
                    let media_path = normalize_ooxml_target("word", rel_target);
                    if is_supported_image_path(&media_path)
                        && let Some(img_bytes) = entries.get(&media_path)
                    {
                        let rel_asset = add_asset(&mut assets, &media_path, img_bytes.clone());
                        rid_to_asset.insert(rid, rel_asset.clone());
                        p_images.push(rel_asset);
                    }
                }
            }
        }
    };

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                maybe_capture_image(&e, &mut p_images);
                match e.local_name().as_ref() {
                    b"tbl" if !in_tbl => {
                        in_tbl = true;
                        cur_table.clear();
                    }
                    b"tr" if in_tbl => cur_tr.clear(),
                    b"tc" if in_tbl => {
                        in_tc = true;
                        cell_text.clear();
                    }
                    b"p" => {
                        in_p = true;
                        p_style.clear();
                        p_text.clear();
                        p_images.clear();
                    }
                    b"pStyle" if in_p => {
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"val"
                                && let Ok(v) = attr.unescape_value()
                            {
                                p_style = v.into_owned();
                            }
                        }
                    }
                    b"r" if in_p => {
                        in_run = true;
                        run_bold = false;
                        run_italic = false;
                        run_text.clear();
                    }
                    b"b" if in_run => run_bold = true,
                    b"i" if in_run => run_italic = true,
                    b"t" if in_run => in_t = true,
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                maybe_capture_image(&e, &mut p_images);
                match e.local_name().as_ref() {
                    b"pStyle" if in_p => {
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"val"
                                && let Ok(v) = attr.unescape_value()
                            {
                                p_style = v.into_owned();
                            }
                        }
                    }
                    b"b" if in_run => run_bold = true,
                    b"i" if in_run => run_italic = true,
                    b"br" if in_run => run_text.push(' '),
                    _ => {}
                }
            }
            Ok(Event::Text(t)) if in_run && in_t => {
                let s = t
                    .decode()
                    .map_err(|e| DocError::InvalidContainer(e.to_string()))?;
                run_text.push_str(&unescape_xml(&s));
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"t" => in_t = false,
                b"r" if in_run => {
                    in_run = false;
                    let chunk = std::mem::take(&mut run_text);
                    if !chunk.is_empty() {
                        if in_tc {
                            cell_text.push_str(&chunk);
                        } else if run_bold && run_italic && !chunk.trim().is_empty() {
                            let _ = write!(p_text, "***{}***", chunk.trim());
                        } else if run_bold
                            && !chunk.trim().is_empty()
                            && heading_from_style(&p_style).is_none()
                        {
                            let _ = write!(p_text, "**{}**", chunk.trim());
                        } else if run_italic
                            && !chunk.trim().is_empty()
                            && heading_from_style(&p_style).is_none()
                        {
                            let _ = write!(p_text, "*{}*", chunk.trim());
                        } else {
                            p_text.push_str(&chunk);
                        }
                    }
                }
                b"p" if in_p => {
                    in_p = false;
                    if in_tc {
                        if !cell_text.is_empty() && !cell_text.ends_with(' ') {
                            cell_text.push(' ');
                        }
                    } else {
                        let line = p_text.trim();
                        if !line.is_empty() {
                            if let Some(lvl) = heading_from_style(&p_style) {
                                body_parts.push(format!("{} {line}", "#".repeat(lvl)));
                            } else {
                                body_parts.push(line.to_owned());
                            }
                        }
                        for img in std::mem::take(&mut p_images) {
                            body_parts.push(format!("![Ảnh minh họa]({img})"));
                        }
                    }
                }
                b"tc" if in_tc => {
                    in_tc = false;
                    cur_tr.push(std::mem::take(&mut cell_text).trim().to_owned());
                }
                b"tr" if in_tbl => {
                    if !cur_tr.is_empty() {
                        cur_table.push(std::mem::take(&mut cur_tr));
                    }
                }
                b"tbl" if in_tbl => {
                    in_tbl = false;
                    if !cur_table.is_empty() {
                        table_count += 1;
                        body_parts.push(format_rows_as_sheet(
                            &format!("docx-{table_count}"),
                            &cur_table,
                        ));
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(DocError::InvalidContainer(e.to_string())),
            _ => {}
        }
        buf.clear();
    }

    let escaped_title = title.replace('"', "\\\"");
    let mut out =
        format!("---\ndemen: 1\ntitle: \"{escaped_title}\"\nlocale: vi-VN\nstorage: auto\n---\n\n");
    out.push_str(&body_parts.join("\n\n"));
    out.push('\n');
    let mode = if assets.is_empty() {
        StorageMode::PlainText
    } else {
        StorageMode::CompressedZip
    };
    Ok(DemenContainer {
        source: out,
        assets,
        mode,
    })
}

fn heading_from_style(style: &str) -> Option<usize> {
    let lower = style.trim().to_ascii_lowercase();
    if lower == "title" {
        return Some(1);
    }
    if let Some(rest) = lower.strip_prefix("heading") {
        let digits = rest.trim();
        if let Ok(n) = digits.parse::<usize>() {
            return Some(n.clamp(1, 6));
        }
    }
    None
}

/// Imports a `.pptx` deck (slides, titles, bullets, native tables, images, speaker notes) into `.demen`.
pub fn import_pptx_bytes_to_demen(bytes: &[u8], title: &str) -> Result<String, DocError> {
    Ok(import_pptx_bytes_to_container(bytes, title)?.source)
}

/// Imports a `.pptx` deck into a [`DemenContainer`], extracting `ppt/media/*` images into `assets/`.
pub fn import_pptx_bytes_to_container(
    bytes: &[u8],
    title: &str,
) -> Result<DemenContainer, DocError> {
    let entries = read_zip_entries(bytes)?;
    let mut slide_paths: Vec<(usize, String)> = entries
        .keys()
        .filter(|k| k.starts_with("ppt/slides/slide") && k.ends_with(".xml"))
        .map(|k| (trailing_number(k).unwrap_or(0), k.clone()))
        .collect();
    slide_paths.sort_by_key(|(n, _)| *n);

    if slide_paths.is_empty() {
        return Err(DocError::InvalidContainer(
            "no slides found in .pptx".into(),
        ));
    }

    let escaped_title = title.replace('"', "\\\"");
    let mut out = format!(
        "---\ndemen: 1\ntitle: \"{escaped_title}\"\nlocale: vi-VN\nstorage: auto\n---\n\n# {title}\n\n"
    );
    let mut assets: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut media_to_asset: HashMap<String, String> = HashMap::new();

    for (pos, (slide_num, slide_path)) in slide_paths.iter().enumerate() {
        let xml = String::from_utf8_lossy(&entries[slide_path]);
        let (slide_title, bullets, tables, embed_rids) = parse_pptx_slide_xml(&xml)?;
        let rel_path = slide_path.replace("ppt/slides/", "ppt/slides/_rels/") + ".rels";
        let slide_rels = entries
            .get(&rel_path)
            .and_then(|rb| parse_rels(&String::from_utf8_lossy(rb)).ok())
            .unwrap_or_default();

        let notes_path = slide_rels
            .values()
            .find(|v| v.contains("notesSlide"))
            .map(|t| normalize_ooxml_target("ppt/slides", t))
            .unwrap_or_else(|| format!("ppt/notesSlides/notesSlide{slide_num}.xml"));

        let notes = entries
            .get(&notes_path)
            .and_then(|nb| parse_pptx_notes_xml(&String::from_utf8_lossy(nb)).ok())
            .filter(|s| !s.is_empty());

        let mut slide_imgs = Vec::new();
        for rid in embed_rids {
            if let Some(target) = slide_rels.get(&rid) {
                let media_path = normalize_ooxml_target("ppt/slides", target);
                if is_supported_image_path(&media_path) {
                    if let Some(existing) = media_to_asset.get(&media_path) {
                        slide_imgs.push(existing.clone());
                    } else if let Some(img_bytes) = entries.get(&media_path) {
                        let rel = add_asset(&mut assets, &media_path, img_bytes.clone());
                        media_to_asset.insert(media_path, rel.clone());
                        slide_imgs.push(rel);
                    }
                }
            }
        }

        let clean_title = slide_title
            .unwrap_or_else(|| format!("Slide {}", pos + 1))
            .replace('"', "\\\"");
        let _ = writeln!(
            out,
            ":::slide {{#slide-{} layout=\"default\" title=\"{clean_title}\"}}",
            pos + 1
        );
        for b in &bullets {
            let _ = writeln!(out, "- {b}");
        }
        if !bullets.is_empty() && (!tables.is_empty() || !slide_imgs.is_empty()) {
            out.push('\n');
        }
        for (ti, tbl) in tables.iter().enumerate() {
            out.push_str(&format_rows_as_sheet(
                &format!("slide-{}-tbl-{}", pos + 1, ti + 1),
                tbl,
            ));
            out.push('\n');
        }
        for img in slide_imgs {
            let _ = writeln!(out, "![Ảnh slide]({img})");
        }
        if let Some(n) = notes {
            let _ = writeln!(out, "\n:::notes\n{n}\n:::");
        }
        out.push_str(":::\n\n");
    }

    let mode = if assets.is_empty() {
        StorageMode::PlainText
    } else {
        StorageMode::CompressedZip
    };
    Ok(DemenContainer {
        source: out.trim_end().to_owned() + "\n",
        assets,
        mode,
    })
}

fn is_supported_image_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
        || lower.ends_with(".svg")
}

#[allow(clippy::type_complexity)]
fn parse_pptx_slide_xml(
    xml: &str,
) -> Result<
    (
        Option<String>,
        Vec<String>,
        Vec<Vec<Vec<String>>>,
        Vec<String>,
    ),
    DocError,
> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut title: Option<String> = None;
    let mut body: Vec<String> = Vec::new();
    let mut tables: Vec<Vec<Vec<String>>> = Vec::new();
    let mut embed_rids: Vec<String> = Vec::new();

    let mut in_sp = false;
    let mut is_title_shape = false;
    let mut sp_paras: Vec<String> = Vec::new();
    let mut cur_p = String::new();
    let mut in_p = false;
    let mut in_t = false;

    let mut in_tbl = false;
    let mut cur_tbl: Vec<Vec<String>> = Vec::new();
    let mut cur_tr: Vec<String> = Vec::new();
    let mut in_tc = false;
    let mut cell_text = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"blip" => {
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"embed"
                            && let Ok(v) = attr.unescape_value()
                        {
                            embed_rids.push(v.into_owned());
                        }
                    }
                }
                b"sp" => {
                    in_sp = true;
                    is_title_shape = false;
                    sp_paras.clear();
                }
                b"ph" if in_sp => {
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"type"
                            && let Ok(v) = attr.unescape_value()
                            && (v == "title" || v == "ctrTitle")
                        {
                            is_title_shape = true;
                        }
                    }
                }
                b"tbl" if !in_tbl => {
                    in_tbl = true;
                    cur_tbl.clear();
                }
                b"tr" if in_tbl => cur_tr.clear(),
                b"tc" if in_tbl => {
                    in_tc = true;
                    cell_text.clear();
                }
                b"p" => {
                    in_p = true;
                    cur_p.clear();
                }
                b"t" if in_p => in_t = true,
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                b"blip" => {
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"embed"
                            && let Ok(v) = attr.unescape_value()
                        {
                            embed_rids.push(v.into_owned());
                        }
                    }
                }
                b"ph" if in_sp => {
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"type"
                            && let Ok(v) = attr.unescape_value()
                            && (v == "title" || v == "ctrTitle")
                        {
                            is_title_shape = true;
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Text(t)) if in_p && in_t => {
                let s = t
                    .decode()
                    .map_err(|e| DocError::InvalidContainer(e.to_string()))?;
                cur_p.push_str(&unescape_xml(&s));
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"t" => in_t = false,
                b"p" if in_p => {
                    in_p = false;
                    let text = cur_p.trim();
                    if in_tc {
                        if !text.is_empty() {
                            if !cell_text.is_empty() {
                                cell_text.push(' ');
                            }
                            cell_text.push_str(text);
                        }
                    } else if in_sp && !text.is_empty() {
                        sp_paras.push(text.to_owned());
                    }
                }
                b"sp" if in_sp => {
                    in_sp = false;
                    if !sp_paras.is_empty() {
                        if is_title_shape || title.is_none() {
                            let first = sp_paras.remove(0);
                            if title.is_none() {
                                title = Some(first);
                            } else {
                                body.push(first);
                            }
                        }
                        body.append(&mut sp_paras);
                    }
                }
                b"tc" if in_tc => {
                    in_tc = false;
                    cur_tr.push(std::mem::take(&mut cell_text).trim().to_owned());
                }
                b"tr" if in_tbl => {
                    if !cur_tr.is_empty() {
                        cur_tbl.push(std::mem::take(&mut cur_tr));
                    }
                }
                b"tbl" if in_tbl => {
                    in_tbl = false;
                    if !cur_tbl.is_empty() {
                        tables.push(std::mem::take(&mut cur_tbl));
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(DocError::InvalidContainer(e.to_string())),
            _ => {}
        }
        buf.clear();
    }

    Ok((title, body, tables, embed_rids))
}

fn parse_pptx_notes_xml(xml: &str) -> Result<String, DocError> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut lines = Vec::new();
    let mut in_body_ph = false;
    let mut in_sp = false;
    let mut in_p = false;
    let mut in_t = false;
    let mut cur_p = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"sp" => {
                    in_sp = true;
                    in_body_ph = true;
                }
                b"ph" if in_sp => {
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"type"
                            && let Ok(v) = attr.unescape_value()
                            && v == "sldNum"
                        {
                            in_body_ph = false;
                        }
                    }
                }
                b"p" if in_sp && in_body_ph => {
                    in_p = true;
                    cur_p.clear();
                }
                b"t" if in_p => in_t = true,
                _ => {}
            },
            Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == b"ph" && in_sp {
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"type"
                            && let Ok(v) = attr.unescape_value()
                            && v == "sldNum"
                        {
                            in_body_ph = false;
                        }
                    }
                }
            }
            Ok(Event::Text(t)) if in_p && in_t => {
                let s = t
                    .decode()
                    .map_err(|e| DocError::InvalidContainer(e.to_string()))?;
                cur_p.push_str(&unescape_xml(&s));
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"t" => in_t = false,
                b"p" if in_p => {
                    in_p = false;
                    let t = cur_p.trim();
                    if !t.is_empty() {
                        lines.push(t.to_owned());
                    }
                }
                b"sp" => in_sp = false,
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(DocError::InvalidContainer(e.to_string())),
            _ => {}
        }
        buf.clear();
    }
    Ok(lines.join("\n"))
}

fn unescape_xml(s: &str) -> String {
    quick_xml::escape::unescape(s)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| s.to_owned())
}

fn normalize_ooxml_target(base_dir: &str, target: &str) -> String {
    let clean = target.replace('\\', "/");
    if let Some(abs) = clean.strip_prefix('/') {
        return abs.to_owned();
    }
    let mut parts: Vec<&str> = base_dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in clean.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn trailing_number(s: &str) -> Option<usize> {
    let stem = s.strip_suffix(".xml").unwrap_or(s);
    let digits: String = stem
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    digits.parse().ok()
}

fn slugify_id(name: &str, fallback_idx: usize) -> String {
    let s: String = name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = s.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        format!("sheet-{fallback_idx}")
    } else {
        trimmed
    }
}
