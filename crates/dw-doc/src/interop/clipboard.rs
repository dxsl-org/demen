//! Smart Copy/Paste bridge between Excel/Word clipboard formats (TSV / HTML) and `.demen` syntax.
use std::fmt::Write;

use crate::calc::EvaluatedSheet;
use crate::render::xml_esc;

/// Converts pasted clipboard content (HTML tables from Excel/Word, rich Word HTML, multi-line TSV,
/// or plain text) into idiomatic `.demen` Markdown / `sheet` blocks.
pub fn smart_paste_to_demen(raw: &str, sheet_id: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("<table") {
        let rows = parse_html_table_rows(trimmed);
        if !rows.is_empty() {
            return format_rows_as_sheet(sheet_id, &rows);
        }
    }

    if looks_like_block_html(&lower) {
        return html_prose_to_markdown(trimmed);
    }

    if let Some(rows) = try_parse_tsv(trimmed) {
        return format_rows_as_sheet(sheet_id, &rows);
    }

    trimmed.to_owned()
}

/// Formats an evaluated sheet as Excel-ready TSV (tab-separated values).
/// When `include_formulas` is `true`, formula cells emit `=FORMULA` so Excel keeps live math.
pub fn sheet_to_tsv(sheet: &EvaluatedSheet, include_formulas: bool) -> String {
    let mut out = String::new();
    let hdr_line: Vec<String> = sheet
        .headers
        .iter()
        .map(|c| sanitize_tsv_cell(&c.raw))
        .collect();
    out.push_str(&hdr_line.join("\t"));

    for row in &sheet.rows {
        out.push('\n');
        let cells: Vec<String> = row
            .iter()
            .map(|c| {
                let is_formula = c.raw.trim_start().starts_with('=');
                let text = if (include_formulas && is_formula)
                    || (!is_formula && !c.raw.trim().is_empty())
                {
                    &c.raw
                } else {
                    &c.formatted
                };
                sanitize_tsv_cell(text)
            })
            .collect();
        out.push_str(&cells.join("\t"));
    }
    out
}

/// Formats an evaluated sheet as a clean semantic HTML `<table>` snippet for pasting into Word/web.
pub fn sheet_to_html_table(sheet: &EvaluatedSheet) -> String {
    let mut out = String::from("<table>\n  <thead>\n    <tr>");
    for h in &sheet.headers {
        let _ = write!(out, "<th>{}</th>", xml_esc(h.raw.trim()));
    }
    out.push_str("</tr>\n  </thead>\n  <tbody>\n");
    for row in &sheet.rows {
        out.push_str("    <tr>");
        for c in row {
            let txt = if !c.formatted.is_empty() {
                &c.formatted
            } else {
                &c.raw
            };
            let _ = write!(out, "<td>{}</td>", xml_esc(txt.trim()));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("  </tbody>\n</table>");
    out
}

pub(crate) fn format_rows_as_sheet(sheet_id: &str, rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let clean_id = sheet_id.trim().trim_start_matches("tbl:");
    let id = if clean_id.is_empty() {
        "pasted"
    } else {
        clean_id
    };

    let mut out = String::new();
    let _ = writeln!(out, "```sheet {{#tbl:{id}}}");
    for (ri, row) in rows.iter().enumerate() {
        out.push('|');
        for ci in 0..cols {
            let cell = row.get(ci).map(String::as_str).unwrap_or("").trim();
            let escaped = cell.replace('|', "\\|").replace(['\r', '\n'], " ");
            let _ = write!(out, " {escaped} |");
        }
        out.push('\n');
        if ri == 0 {
            out.push('|');
            for _ in 0..cols {
                out.push_str("---|");
            }
            out.push('\n');
        }
    }
    out.push_str("```");
    out
}

fn sanitize_tsv_cell(s: &str) -> String {
    s.trim().replace(['\t', '\r', '\n'], " ")
}

fn try_parse_tsv(text: &str) -> Option<Vec<Vec<String>>> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    if lines.len() < 2 {
        return None;
    }
    let tabbed = lines.iter().filter(|l| l.contains('\t')).count();
    if tabbed < 2 {
        return None;
    }
    let rows: Vec<Vec<String>> = lines
        .into_iter()
        .map(|l| l.split('\t').map(|c| c.trim().to_owned()).collect())
        .collect();
    if rows.iter().any(|r| r.len() >= 2) {
        Some(rows)
    } else {
        None
    }
}

fn parse_html_table_rows(html: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(tr_start_rel) = lower[pos..].find("<tr") {
        let tr_start = pos + tr_start_rel;
        let Some(tr_tag_end_rel) = lower[tr_start..].find('>') else {
            break;
        };
        let content_start = tr_start + tr_tag_end_rel + 1;
        let tr_end = lower[content_start..]
            .find("</tr>")
            .map(|e| content_start + e)
            .unwrap_or(html.len());
        let row_html = &html[content_start..tr_end];
        let cells = parse_html_row_cells(row_html);
        if !cells.is_empty() {
            rows.push(cells);
        }
        pos = tr_end.saturating_add(5).min(html.len());
    }
    rows
}

fn parse_html_row_cells(row_html: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let lower = row_html.to_ascii_lowercase();
    let mut pos = 0usize;
    while pos < row_html.len() {
        let next_td = lower[pos..].find("<td");
        let next_th = lower[pos..].find("<th");
        let (rel, close_tag) = match (next_td, next_th) {
            (Some(a), Some(b)) if a <= b => (a, "</td>"),
            (Some(_), Some(b)) => (b, "</th>"),
            (Some(a), None) => (a, "</td>"),
            (None, Some(b)) => (b, "</th>"),
            (None, None) => break,
        };
        let start = pos + rel;
        let Some(tag_end_rel) = lower[start..].find('>') else {
            break;
        };
        let c_start = start + tag_end_rel + 1;
        let c_end = lower[c_start..]
            .find(close_tag)
            .map(|e| c_start + e)
            .unwrap_or(row_html.len());
        let text = decode_html_entities(&strip_tags(&row_html[c_start..c_end]));
        cells.push(text.trim().to_owned());
        pos = c_end.saturating_add(close_tag.len()).min(row_html.len());
    }
    cells
}

fn looks_like_block_html(lower: &str) -> bool {
    [
        "<h1",
        "<h2",
        "<h3",
        "<h4",
        "<p",
        "<ul",
        "<ol",
        "<li",
        "<blockquote",
        "<strong",
        "<b",
        "<em",
        "<i",
    ]
    .iter()
    .any(|tag| lower.contains(tag))
}

fn html_prose_to_markdown(html: &str) -> String {
    let mut s = html.to_owned();
    // Strip style/script blocks safely
    for tag in ["style", "script", "head"] {
        s = strip_tag_block(&s, tag);
    }
    for (from, to) in [
        ("<h1>", "\n\n# "),
        ("</h1>", "\n\n"),
        ("<h2>", "\n\n## "),
        ("</h2>", "\n\n"),
        ("<h3>", "\n\n### "),
        ("</h3>", "\n\n"),
        ("<h4>", "\n\n#### "),
        ("</h4>", "\n\n"),
        ("<strong>", "**"),
        ("</strong>", "**"),
        ("<b>", "**"),
        ("</b>", "**"),
        ("<em>", "*"),
        ("</em>", "*"),
        ("<i>", "*"),
        ("</i>", "*"),
        ("<li>", "\n- "),
        ("</li>", ""),
        ("<blockquote>", "\n> "),
        ("</blockquote>", "\n\n"),
        ("<br>", "\n"),
        ("<br/>", "\n"),
        ("<br />", "\n"),
        ("</p>", "\n\n"),
        ("</div>", "\n"),
    ] {
        s = replace_ascii_case_insensitive(&s, from, to);
    }
    // Also convert tags with attributes like `<h1 class="...">`, `<p ...>`, `<li ...>`
    let stripped = strip_tags(&s);
    let decoded = decode_html_entities(&stripped);
    collapse_blank_lines(&decoded)
}

fn strip_tag_block(input: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut cur = input.to_owned();
    loop {
        let lower = cur.to_ascii_lowercase();
        let Some(start) = lower.find(&open) else {
            break;
        };
        let end = lower[start..]
            .find(&close)
            .map(|e| start + e + close.len())
            .unwrap_or(cur.len());
        cur.replace_range(start..end, "");
    }
    cur
}

fn replace_ascii_case_insensitive(input: &str, needle: &str, replacement: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let needle_lower = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find(&needle_lower) {
        out.push_str(&input[pos..pos + rel]);
        out.push_str(replacement);
        pos += rel + needle.len();
    }
    out.push_str(&input[pos..]);
    out
}

fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in input.chars() {
        if in_tag {
            if ch == '>' {
                in_tag = false;
                let lower = tag_buf.trim().to_ascii_lowercase();
                if lower.starts_with("h1") {
                    out.push_str("\n\n# ");
                } else if lower.starts_with("h2") {
                    out.push_str("\n\n## ");
                } else if lower.starts_with("h3") {
                    out.push_str("\n\n### ");
                } else if lower.starts_with("p ") || lower == "p" {
                    out.push_str("\n\n");
                } else if lower.starts_with("li ") || lower == "li" {
                    out.push_str("\n- ");
                }
                tag_buf.clear();
            } else {
                tag_buf.push(ch);
            }
        } else if ch == '<' {
            in_tag = true;
            tag_buf.clear();
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn decode_html_entities(input: &str) -> String {
    let mut s = input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'");
    // Decode numeric `&#NNNN;` entities cleanly
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(pos) = rest.find("&#") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 2..];
        if let Some(semi) = after.find(';') {
            let num_str = &after[..semi];
            let parsed = if let Some(hex) = num_str
                .strip_prefix('x')
                .or_else(|| num_str.strip_prefix('X'))
            {
                u32::from_str_radix(hex, 16).ok()
            } else {
                num_str.parse::<u32>().ok()
            };
            if let Some(ch) = parsed.and_then(char::from_u32) {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push_str("&#");
        rest = after;
    }
    out.push_str(rest);
    std::mem::swap(&mut s, &mut out);
    s
}

fn collapse_blank_lines(input: &str) -> String {
    let mut out = Vec::new();
    let mut blank = 0usize;
    for line in input.lines() {
        let t = line.trim();
        if t.is_empty() {
            blank += 1;
            if blank <= 1 && !out.is_empty() {
                out.push(String::new());
            }
        } else {
            blank = 0;
            out.push(t.to_owned());
        }
    }
    out.join("\n").trim().to_owned()
}
