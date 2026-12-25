//! Surgical, lossless edits to `.demen` source text using recorded AST byte spans.
use crate::DocError;
use crate::ast::{Block, SheetBlock};
use crate::parser::{normalize_id, parse};

/// Updates the cell at (`row_1based`, `col_0based`) in the sheet matching `sheet_id`
/// while preserving all surrounding text byte-for-byte.
pub fn edit_sheet_cell(
    source: &str,
    sheet_id: &str,
    row_1based: usize,
    col_0based: usize,
    new_raw: &str,
) -> Result<String, DocError> {
    let doc = parse(source)?;
    let target_norm = normalize_id(sheet_id);
    let sheet = find_sheet(&doc.blocks, sheet_id, target_norm)
        .ok_or_else(|| DocError::SheetNotFound(sheet_id.to_owned()))?;
    let cell = sheet
        .cell(row_1based, col_0based)
        .ok_or_else(|| DocError::CellNotFound {
            sheet_id: sheet_id.to_owned(),
            row: row_1based,
            col: col_0based,
        })?;

    let escaped = escape_unescaped_pipes(new_raw.trim());
    let replacement = if escaped.is_empty() {
        " ".to_owned()
    } else {
        format!(" {escaped} ")
    };

    let mut out = String::with_capacity(source.len() + replacement.len());
    out.push_str(&source[..cell.span.start]);
    out.push_str(&replacement);
    out.push_str(&source[cell.span.end..]);
    Ok(out)
}

/// Inserts a new data row at the end of `sheet_id` right before its closing fence,
/// preserving surrounding text verbatim.
pub fn add_sheet_row(
    source: &str,
    sheet_id: &str,
    initial_values: Option<&[&str]>,
) -> Result<String, DocError> {
    let doc = parse(source)?;
    let target_norm = normalize_id(sheet_id);
    let sheet = find_sheet(&doc.blocks, sheet_id, target_norm)
        .ok_or_else(|| DocError::SheetNotFound(sheet_id.to_owned()))?;
    let col_count = sheet.col_count().max(1);
    let block_slice = &source[sheet.span.start..sheet.span.end];
    let nl = detect_line_ending(block_slice);

    let mut cells = Vec::with_capacity(col_count);
    for c in 0..col_count {
        let raw = initial_values
            .and_then(|vals| vals.get(c).copied())
            .unwrap_or("")
            .trim();
        let escaped = escape_unescaped_pipes(raw);
        if escaped.is_empty() {
            cells.push(" ".to_owned());
        } else {
            cells.push(format!(" {escaped} "));
        }
    }
    let new_row = format!("|{}|", cells.join("|"));

    let updated_block = if let Some(last_nl) = block_slice.rfind('\n') {
        let line_start = last_nl + 1;
        let closing = block_slice[line_start..].trim();
        if closing.starts_with("```") || closing.starts_with("~~~") {
            let mut buf = String::with_capacity(block_slice.len() + new_row.len() + 2);
            buf.push_str(&block_slice[..line_start]);
            buf.push_str(&new_row);
            buf.push_str(nl);
            buf.push_str(&block_slice[line_start..]);
            buf
        } else {
            format!("{block_slice}{nl}{new_row}")
        }
    } else {
        format!("{block_slice}{nl}{new_row}")
    };

    let mut out = String::with_capacity(source.len() + new_row.len() + 2);
    out.push_str(&source[..sheet.span.start]);
    out.push_str(&updated_block);
    out.push_str(&source[sheet.span.end..]);
    Ok(out)
}

/// Appends a new column titled `header_name` to `sheet_id` inside its byte span,
/// preserving surrounding document bytes verbatim.
pub fn add_sheet_column(
    source: &str,
    sheet_id: &str,
    header_name: &str,
) -> Result<String, DocError> {
    let doc = parse(source)?;
    let target_norm = normalize_id(sheet_id);
    let sheet = find_sheet(&doc.blocks, sheet_id, target_norm)
        .ok_or_else(|| DocError::SheetNotFound(sheet_id.to_owned()))?;
    let block_slice = &source[sheet.span.start..sheet.span.end];
    let nl = detect_line_ending(block_slice);
    let escaped_hdr = escape_unescaped_pipes(header_name.trim());
    let hdr_label = if escaped_hdr.is_empty() {
        format!("Cột {}", sheet.col_count() + 1)
    } else {
        escaped_hdr
    };

    let mut rewritten = Vec::new();
    let mut pipe_row_idx = 0usize;
    let mut has_separator = false;
    let lines: Vec<&str> = block_slice.split('\n').collect();
    let last_idx = lines.len().saturating_sub(1);

    for (idx, raw_line) in lines.iter().enumerate() {
        let had_cr = raw_line.ends_with('\r');
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim();
        let is_fence = idx == 0
            || (idx == last_idx && (trimmed.starts_with("```") || trimmed.starts_with("~~~")));

        if !is_fence && trimmed.starts_with('|') {
            let trimmed_end = line.trim_end();
            let base = trimmed_end.strip_suffix('|').unwrap_or(trimmed_end);
            let new_line = if pipe_row_idx == 0 {
                pipe_row_idx += 1;
                format!("{base}| {hdr_label} |")
            } else if pipe_row_idx == 1 && is_sep_line(trimmed) {
                pipe_row_idx += 1;
                has_separator = true;
                format!("{base}|---:|")
            } else {
                pipe_row_idx += 1;
                format!("{base}|  |")
            };
            rewritten.push(if had_cr {
                format!("{new_line}\r")
            } else {
                new_line
            });
            let _ = has_separator;
        } else {
            rewritten.push((*raw_line).to_owned());
        }
    }

    let updated_block = rewritten.join("\n");
    let _ = nl;
    let mut out = String::with_capacity(source.len() + hdr_label.len() + 32);
    out.push_str(&source[..sheet.span.start]);
    out.push_str(&updated_block);
    out.push_str(&source[sheet.span.end..]);
    Ok(out)
}

/// Deletes data row `row_1based` (`>= 2`) from `sheet_id`.
pub fn delete_sheet_row(
    source: &str,
    sheet_id: &str,
    row_1based: usize,
) -> Result<String, DocError> {
    if row_1based < 2 {
        return Err(DocError::CellNotFound {
            sheet_id: sheet_id.to_owned(),
            row: row_1based,
            col: 0,
        });
    }
    let doc = parse(source)?;
    let target_norm = normalize_id(sheet_id);
    let sheet = find_sheet(&doc.blocks, sheet_id, target_norm)
        .ok_or_else(|| DocError::SheetNotFound(sheet_id.to_owned()))?;
    let target_data_idx = row_1based - 2;
    if target_data_idx >= sheet.rows.len() {
        return Err(DocError::CellNotFound {
            sheet_id: sheet_id.to_owned(),
            row: row_1based,
            col: 0,
        });
    }

    let block_slice = &source[sheet.span.start..sheet.span.end];
    let lines: Vec<&str> = block_slice.split('\n').collect();
    let last_idx = lines.len().saturating_sub(1);
    let mut kept = Vec::with_capacity(lines.len());
    let mut pipe_row_idx = 0usize;
    let mut data_idx = 0usize;
    let mut removed = false;

    for (idx, raw_line) in lines.iter().enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim();
        let is_fence = idx == 0
            || (idx == last_idx && (trimmed.starts_with("```") || trimmed.starts_with("~~~")));

        if !is_fence && trimmed.starts_with('|') {
            if pipe_row_idx == 0 || (pipe_row_idx == 1 && is_sep_line(trimmed)) {
                pipe_row_idx += 1;
                kept.push(*raw_line);
            } else {
                pipe_row_idx += 1;
                if data_idx == target_data_idx && !removed {
                    removed = true;
                } else {
                    kept.push(*raw_line);
                }
                data_idx += 1;
            }
        } else {
            kept.push(*raw_line);
        }
    }

    if !removed {
        return Err(DocError::CellNotFound {
            sheet_id: sheet_id.to_owned(),
            row: row_1based,
            col: 0,
        });
    }

    let updated_block = kept.join("\n");
    let mut out = String::with_capacity(source.len());
    out.push_str(&source[..sheet.span.start]);
    out.push_str(&updated_block);
    out.push_str(&source[sheet.span.end..]);
    Ok(out)
}

/// Replaces top-level `doc.blocks[block_index]` cleanly with `new_block_source`.
pub fn replace_block_source(
    source: &str,
    block_index: usize,
    new_block_source: &str,
) -> Result<String, DocError> {
    let doc = parse(source)?;
    let block = doc
        .blocks
        .get(block_index)
        .ok_or(DocError::BlockNotFound(block_index))?;
    let span = block.span();
    let replacement = new_block_source.trim_end_matches(['\r', '\n']);

    let mut out = String::with_capacity(source.len() + replacement.len());
    out.push_str(&source[..span.start]);
    out.push_str(replacement);
    out.push_str(&source[span.end..]);
    Ok(out)
}

/// Deletes top-level `doc.blocks[block_index]` and collapses excess surrounding blank lines.
pub fn delete_block(source: &str, block_index: usize) -> Result<String, DocError> {
    let doc = parse(source)?;
    let block = doc
        .blocks
        .get(block_index)
        .ok_or(DocError::BlockNotFound(block_index))?;
    let span = block.span();
    let nl = detect_line_ending(source);

    let before = source[..span.start].trim_end_matches(['\r', '\n']);
    let after = source[span.end..].trim_start_matches(['\r', '\n']);

    let out = match (before.is_empty(), after.is_empty()) {
        (true, true) => String::new(),
        (true, false) => format!("{after}{}", trailing_nl(source, nl)),
        (false, true) => format!("{before}{nl}"),
        (false, false) => format!("{before}{nl}{nl}{after}"),
    };
    Ok(out)
}

/// Moves top-level `doc.blocks[block_index]` up (`delta == -1`) or down (`delta == 1`).
pub fn move_block(source: &str, block_index: usize, delta: isize) -> Result<String, DocError> {
    let doc = parse(source)?;
    let len = doc.blocks.len();
    if block_index >= len {
        return Err(DocError::BlockNotFound(block_index));
    }
    if delta == 0 || delta.unsigned_abs() != 1 {
        return Ok(source.to_owned());
    }
    let target_isize = block_index as isize + delta;
    if target_isize < 0 || target_isize >= len as isize {
        return Ok(source.to_owned());
    }
    let target_index = target_isize as usize;
    let (first_idx, second_idx) = if block_index < target_index {
        (block_index, target_index)
    } else {
        (target_index, block_index)
    };

    let s1 = doc.blocks[first_idx].span();
    let s2 = doc.blocks[second_idx].span();
    if s1.end > s2.start {
        return Ok(source.to_owned());
    }

    let first_text = &source[s1.start..s1.end];
    let gap = &source[s1.end..s2.start];
    let second_text = &source[s2.start..s2.end];

    let mut out = String::with_capacity(source.len());
    out.push_str(&source[..s1.start]);
    out.push_str(second_text);
    out.push_str(gap);
    out.push_str(first_text);
    out.push_str(&source[s2.end..]);
    Ok(out)
}

/// Inserts `snippet` after `after_block_index` (or at the end of the document if `None`
/// or out of bounds) with clean blank-line separation.
pub fn insert_block_after(
    source: &str,
    after_block_index: Option<usize>,
    snippet: &str,
) -> Result<String, DocError> {
    let clean_snippet = snippet.trim();
    if clean_snippet.is_empty() {
        return Ok(source.to_owned());
    }
    let nl = detect_line_ending(source);
    let doc = parse(source)?;

    if let Some(idx) = after_block_index
        && let Some(block) = doc.blocks.get(idx)
    {
        let end = block.span().end;
        let before = &source[..end];
        let after = source[end..].trim_start_matches(['\r', '\n']);
        let out = if after.is_empty() {
            format!("{before}{nl}{nl}{clean_snippet}{nl}")
        } else {
            format!("{before}{nl}{nl}{clean_snippet}{nl}{nl}{after}")
        };
        return Ok(out);
    }

    let trimmed = source.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() {
        Ok(format!("{clean_snippet}{nl}"))
    } else {
        Ok(format!("{trimmed}{nl}{nl}{clean_snippet}{nl}"))
    }
}

/// Updates or inserts `title: "..."` in the document's YAML frontmatter.
pub fn update_frontmatter_title(source: &str, new_title: &str) -> String {
    let nl = detect_line_ending(source);
    let escaped_title = new_title.trim().replace('"', "\\\"");
    let title_line = format!("title: \"{escaped_title}\"");

    if let Ok(doc) = parse(source)
        && let Some(span) = doc.frontmatter.span
    {
        let fm = &source[span.start..span.end];
        let mut out_lines = Vec::new();
        let mut replaced = false;
        let raw_lines: Vec<&str> = fm.split('\n').collect();
        let last_non_empty = raw_lines
            .iter()
            .rposition(|l| {
                let t = l.trim();
                t == "---" || t == "..."
            })
            .unwrap_or(raw_lines.len().saturating_sub(1));

        for (idx, raw_line) in raw_lines.iter().enumerate() {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let had_cr = raw_line.ends_with('\r');
            if idx == last_non_empty && !replaced {
                out_lines.push(if had_cr {
                    format!("{title_line}\r")
                } else {
                    title_line.clone()
                });
                replaced = true;
            }
            if idx > 0 && idx < last_non_empty && line.trim_start().starts_with("title:") && !replaced
            {
                replaced = true;
                out_lines.push(if had_cr {
                    format!("{title_line}\r")
                } else {
                    title_line.clone()
                });
            } else {
                out_lines.push((*raw_line).to_owned());
            }
        }
        let mut res = out_lines.join("\n");
        res.push_str(&source[span.end..]);
        return res;
    }

    format!("---{nl}demen: 1{nl}{title_line}{nl}storage: auto{nl}---{nl}{nl}{}", source.trim_start_matches('\u{FEFF}'))
}

fn find_sheet<'a>(
    blocks: &'a [Block],
    exact_id: &str,
    norm_id: &str,
) -> Option<&'a SheetBlock> {
    for block in blocks {
        match block {
            Block::Sheet(sheet) => {
                if sheet.id == exact_id || normalize_id(&sheet.id) == norm_id {
                    return Some(sheet);
                }
            }
            Block::Slide(slide) => {
                if let Some(found) = find_sheet(&slide.blocks, exact_id, norm_id) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn detect_line_ending(s: &str) -> &'static str {
    if s.contains("\r\n") { "\r\n" } else { "\n" }
}

fn trailing_nl(s: &str, nl: &'static str) -> &'static str {
    if s.ends_with('\n') { nl } else { "" }
}

fn is_sep_line(trimmed: &str) -> bool {
    let inner = trimmed.trim_matches('|');
    if inner.is_empty() {
        return false;
    }
    let mut has_dash = false;
    for part in inner.split('|') {
        let cell = part.trim();
        if cell.is_empty() {
            continue;
        }
        if !cell.chars().all(|c| c == '-' || c == ':' || c.is_whitespace()) || !cell.contains('-')
        {
            return false;
        }
        has_dash = true;
    }
    has_dash
}

fn escape_unescaped_pipes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'|' {
            let mut backslashes = 0usize;
            let mut k = i;
            while k > 0 && bytes[k - 1] == b'\\' {
                backslashes += 1;
                k -= 1;
            }
            if backslashes.is_multiple_of(2) {
                out.push('\\');
            }
            out.push('|');
            i += 1;
        } else {
            let ch = input[i..].chars().next().unwrap_or('|');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}
