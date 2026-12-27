//! Lossless parser for `.demen` documents, recording UTF-8 byte spans for blocks and spreadsheet cells.
use std::collections::BTreeMap;

use crate::DocError;
use crate::ast::{
    Block, ChartBlock, DemenDocument, DiagramBlock, Frontmatter, Inline, MathSyntax, ParamValue,
    PlotBlock, RefKind, ReferencesBlock, SheetBlock, SheetCell, SlideBlock, Span,
};
use crate::format::FormatSpec;

/// Normalizes a block identifier by stripping standard semantic prefixes (`tbl:`, `fig:`, `eq:`, `sec:`).
pub fn normalize_id(raw: &str) -> &str {
    let trimmed = raw.trim();
    for prefix in ["tbl:", "fig:", "eq:", "sec:"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest;
        }
    }
    trimmed
}

#[derive(Debug, Clone, Copy)]
struct Line<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    next_start: usize,
}

fn split_lines(source: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let bytes = source.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let line_start = i;
        while i < bytes.len() && bytes[i] != b'\n' {
            i += 1;
        }
        let raw_end = i;
        let line_end = if raw_end > line_start && bytes[raw_end - 1] == b'\r' {
            raw_end - 1
        } else {
            raw_end
        };
        let next_start = if i < bytes.len() && bytes[i] == b'\n' {
            i += 1;
            i
        } else {
            i
        };
        lines.push(Line {
            text: &source[line_start..line_end],
            start: line_start,
            end: line_end,
            next_start,
        });
    }
    lines
}

#[derive(Default)]
struct IdGen {
    sheet: usize,
    chart: usize,
    plot: usize,
    diagram: usize,
    slide: usize,
    refs: usize,
}

impl IdGen {
    fn next_sheet(&mut self) -> String {
        self.sheet += 1;
        format!("sheet-{}", self.sheet)
    }

    fn next_chart(&mut self) -> String {
        self.chart += 1;
        format!("chart-{}", self.chart)
    }

    fn next_plot(&mut self) -> String {
        self.plot += 1;
        format!("plot-{}", self.plot)
    }

    fn next_diagram(&mut self) -> String {
        self.diagram += 1;
        format!("diagram-{}", self.diagram)
    }

    fn next_slide(&mut self) -> String {
        self.slide += 1;
        format!("slide-{}", self.slide)
    }

    fn next_refs(&mut self) -> String {
        self.refs += 1;
        format!("refs-{}", self.refs)
    }
}

/// Parses a UTF-8 `.demen` source string into a [`DemenDocument`].
pub fn parse(source: &str) -> Result<DemenDocument, DocError> {
    let lines = split_lines(source);
    let mut idx = 0usize;
    let frontmatter = parse_frontmatter(source, &lines, &mut idx);
    let mut ids = IdGen::default();
    let blocks = parse_blocks(source, &lines, &mut idx, &mut ids, false);
    Ok(DemenDocument {
        frontmatter,
        blocks,
    })
}

fn parse_frontmatter(source: &str, lines: &[Line<'_>], idx: &mut usize) -> Frontmatter {
    let mut fm = Frontmatter::default();
    let Some(first) = lines.first() else {
        return fm;
    };
    let first_trimmed = first.text.trim_start_matches('\u{FEFF}').trim();
    if first_trimmed != "---" {
        return fm;
    }
    let mut close_idx = None;
    for (i, line) in lines.iter().enumerate().skip(1) {
        let t = line.text.trim();
        if t == "---" || t == "..." {
            close_idx = Some(i);
            break;
        }
    }
    let Some(end_line) = close_idx else {
        return fm;
    };

    let mut in_params = false;
    let mut in_references = false;
    for line in &lines[1..end_line] {
        let raw = line.text;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let is_indented = raw.starts_with(' ') || raw.starts_with('\t');
        if is_indented && in_params {
            if let Some((k, v)) = trimmed.split_once(':') {
                let key = k.trim().to_owned();
                if !key.is_empty() {
                    fm.params.insert(key, parse_param_value(v.trim()));
                }
            }
            continue;
        }
        if is_indented && in_references {
            if let Some((k, v)) = trimmed.split_once(':') {
                let key = k.trim().trim_start_matches('@').to_owned();
                let val = unquote(v.trim()).to_owned();
                if !key.is_empty() && !val.is_empty() {
                    fm.references.insert(key, val);
                }
            }
            continue;
        }
        in_params = false;
        in_references = false;
        let Some((k, v)) = trimmed.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = unquote(v.trim());
        match key {
            "demen" => {
                if let Ok(ver) = val.parse::<u32>() {
                    fm.version = ver;
                }
            }
            "title" => fm.title = Some(val.to_owned()),
            "author" => fm.author = Some(val.to_owned()),
            "locale" => fm.locale = Some(val.to_owned()),
            "storage" => fm.storage = Some(val.to_owned()),
            "params" if v.trim().is_empty() => {
                in_params = true;
            }
            "references" | "bibliography" if v.trim().is_empty() => {
                in_references = true;
            }
            other => {
                fm.extra.insert(other.to_owned(), val.to_owned());
            }
        }
    }

    fm.span = Some(Span {
        start: first.start,
        end: lines[end_line].next_start.min(source.len()),
    });
    *idx = end_line + 1;
    fm
}

fn parse_param_value(raw: &str) -> ParamValue {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("true") {
        return ParamValue::Bool(true);
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return ParamValue::Bool(false);
    }
    if !trimmed.starts_with('"')
        && !trimmed.starts_with('\'')
        && let Ok(num) = trimmed.parse::<f64>()
        && num.is_finite()
    {
        return ParamValue::Number(num);
    }
    ParamValue::Text(unquote(trimmed).to_owned())
}

fn parse_blocks(
    source: &str,
    lines: &[Line<'_>],
    idx: &mut usize,
    ids: &mut IdGen,
    stop_on_slide_end: bool,
) -> Vec<Block> {
    let mut blocks = Vec::new();
    while *idx < lines.len() {
        let line = lines[*idx];
        let trimmed = line.text.trim();

        if trimmed.is_empty() {
            *idx += 1;
            continue;
        }

        if stop_on_slide_end && (trimmed == ":::" || trimmed.starts_with(":::notes")) {
            break;
        }

        if let Some(fence) = parse_fence_open(trimmed) {
            blocks.push(parse_fenced_block(source, lines, idx, fence, ids));
            continue;
        }

        if trimmed.starts_with("$$") {
            blocks.push(parse_display_math(source, lines, idx));
            continue;
        }

        if trimmed.starts_with(":::slide") && !stop_on_slide_end {
            blocks.push(parse_slide_block(source, lines, idx, ids));
            continue;
        }

        if let Some(heading) = parse_heading_line(line) {
            blocks.push(heading);
            *idx += 1;
            continue;
        }

        if is_thematic_break(trimmed) {
            blocks.push(Block::ThematicBreak {
                span: Span {
                    start: line.start,
                    end: line.end,
                },
            });
            *idx += 1;
            continue;
        }

        blocks.push(parse_paragraph(source, lines, idx, stop_on_slide_end));
    }
    blocks
}

#[derive(Debug, Clone)]
struct FenceOpen {
    marker: char,
    len: usize,
    info: String,
}

fn parse_fence_open(trimmed: &str) -> Option<FenceOpen> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|&c| c == first).count();
    if len < 3 {
        return None;
    }
    let info = trimmed[len..].trim().to_owned();
    if first == '`' && info.contains('`') {
        return None;
    }
    Some(FenceOpen {
        marker: first,
        len,
        info,
    })
}

fn is_fence_close(trimmed: &str, marker: char, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == marker).count();
    count >= min_len && trimmed[count..].trim().is_empty()
}

#[derive(Default, Debug)]
struct Attrs {
    id: Option<String>,
    classes: Vec<String>,
    kv: BTreeMap<String, String>,
}

/// Splits optional trailing `{...}` attributes from text while ignoring `{{expr}}`.
fn split_trailing_attrs(input: &str) -> (&str, Option<Attrs>) {
    let trimmed = input.trim_end();
    if !trimmed.ends_with('}') || trimmed.ends_with("}}") {
        return (input, None);
    }
    let bytes = trimmed.as_bytes();
    let mut in_quote: Option<u8> = None;
    let mut open_pos = None;
    for (pos, &b) in bytes.iter().enumerate() {
        if let Some(q) = in_quote {
            if b == q && (pos == 0 || bytes[pos - 1] != b'\\') {
                in_quote = None;
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            in_quote = Some(b);
            continue;
        }
        if b == b'{' {
            open_pos = Some(pos);
        }
    }
    let Some(start) = open_pos else {
        return (input, None);
    };
    if start > 0 && bytes[start - 1] == b'{' {
        return (input, None);
    }
    if start + 1 < trimmed.len() && bytes[start + 1] == b'{' {
        return (input, None);
    }
    if start > 0 && !bytes[start - 1].is_ascii_whitespace() {
        return (input, None);
    }
    let inner = &trimmed[start + 1..trimmed.len() - 1];
    let attrs = parse_attrs(inner);
    (&trimmed[..start], Some(attrs))
}

fn parse_attrs(inner: &str) -> Attrs {
    let mut attrs = Attrs::default();
    let tokens = tokenize_attrs(inner);
    for tok in tokens {
        if let Some(id) = tok.strip_prefix('#') {
            if !id.is_empty() {
                attrs.id = Some(id.to_owned());
            }
        } else if let Some(cls) = tok.strip_prefix('.') {
            if !cls.is_empty() {
                attrs.classes.push(cls.to_owned());
            }
        } else if let Some((k, v)) = tok.split_once('=') {
            let key = k.trim().to_owned();
            let val = unquote(v.trim()).to_owned();
            if !key.is_empty() {
                attrs.kv.insert(key, val);
            }
        }
    }
    attrs
}

fn tokenize_attrs(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in input.chars() {
        if let Some(q) = quote {
            cur.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            cur.push(ch);
        } else if ch.is_whitespace() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn unquote(s: &str) -> &str {
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn parse_fence_info(info: &str) -> (String, Attrs) {
    let (head, attrs_opt) = split_trailing_attrs(info);
    let lang = head.split_whitespace().next().unwrap_or("").to_owned();
    (lang, attrs_opt.unwrap_or_default())
}

fn parse_fenced_block(
    source: &str,
    lines: &[Line<'_>],
    idx: &mut usize,
    fence: FenceOpen,
    ids: &mut IdGen,
) -> Block {
    let open_line = lines[*idx];
    let body_start_idx = *idx + 1;
    let mut close_idx = None;
    let mut i = body_start_idx;
    while i < lines.len() {
        if is_fence_close(lines[i].text.trim(), fence.marker, fence.len) {
            close_idx = Some(i);
            break;
        }
        i += 1;
    }

    let body_end_idx = close_idx.unwrap_or(lines.len());
    let block_end = close_idx
        .map(|ci| lines[ci].end)
        .unwrap_or_else(|| lines.last().map(|l| l.end).unwrap_or(open_line.end));
    let span = Span {
        start: open_line.start,
        end: block_end.min(source.len()),
    };

    let body = if body_start_idx < body_end_idx {
        lines[body_start_idx..body_end_idx]
            .iter()
            .map(|l| l.text)
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        String::new()
    };

    *idx = close_idx.map(|ci| ci + 1).unwrap_or(lines.len());

    let (lang, attrs) = parse_fence_info(&fence.info);
    match lang.as_str() {
        "sheet" => Block::Sheet(parse_sheet_block(
            &lines[body_start_idx..body_end_idx],
            attrs,
            span,
            ids,
        )),
        "chart" => Block::Chart(parse_chart_block(&body, attrs, span, ids)),
        "plot" => Block::Plot(parse_plot_block(&body, attrs, span, ids)),
        "diagram" => Block::Diagram(parse_diagram_block(&body, attrs, span, ids)),
        "references" | "bibliography" | "bib" => {
            Block::References(parse_references_block(&body, attrs, span, ids))
        }
        "math" | "math:latex" => Block::MathDisplay {
            syntax: MathSyntax::Latex,
            body: body.trim().to_owned(),
            id: attrs.id,
            span,
        },
        "math:typst" => Block::MathDisplay {
            syntax: MathSyntax::Typst,
            body: body.trim().to_owned(),
            id: attrs.id,
            span,
        },
        _ => Block::CodeBlock {
            lang,
            info: fence.info,
            body,
            span,
        },
    }
}

fn parse_sheet_block(
    body_lines: &[Line<'_>],
    attrs: Attrs,
    span: Span,
    ids: &mut IdGen,
) -> SheetBlock {
    let id = attrs.id.unwrap_or_else(|| ids.next_sheet());
    let title = attrs.kv.get("title").cloned();
    let column_formats = attrs
        .kv
        .get("format")
        .map(|s| parse_column_formats(s))
        .unwrap_or_default();

    let mut headers = Vec::new();
    let mut rows = Vec::new();
    let mut seen_header = false;
    let mut checked_separator = false;

    for line in body_lines {
        let trimmed = line.text.trim();
        if trimmed.is_empty() || !trimmed.starts_with('|') {
            continue;
        }
        if !seen_header {
            headers = parse_pipe_row(line, 1);
            seen_header = true;
            continue;
        }
        if !checked_separator {
            checked_separator = true;
            if is_separator_row(trimmed) {
                continue;
            }
        }
        let row_num = rows.len() + 2;
        rows.push(parse_pipe_row(line, row_num));
    }

    SheetBlock {
        id,
        title,
        column_formats,
        headers,
        rows,
        span,
    }
}

fn parse_column_formats(spec: &str) -> BTreeMap<String, FormatSpec> {
    let mut map = BTreeMap::new();
    for entry in spec.split([',', ';']) {
        let entry = entry.trim();
        let Some((col, fmt)) = entry.split_once(':') else {
            continue;
        };
        if let Some(parsed) = FormatSpec::parse(fmt) {
            map.insert(col.trim().to_ascii_uppercase(), parsed);
        }
    }
    map
}

fn is_separator_row(trimmed: &str) -> bool {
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
        if !cell
            .chars()
            .all(|c| c == '-' || c == ':' || c.is_whitespace())
            || !cell.contains('-')
        {
            return false;
        }
        has_dash = true;
    }
    has_dash
}

fn parse_pipe_row(line: &Line<'_>, row_1based: usize) -> Vec<SheetCell> {
    let bytes = line.text.as_bytes();
    let mut pipes = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'|' && !is_escaped(bytes, i) {
            pipes.push(i);
        }
        i += 1;
    }
    if pipes.len() < 2 {
        return Vec::new();
    }
    let mut cells = Vec::with_capacity(pipes.len() - 1);
    for (col, pair) in pipes.windows(2).enumerate() {
        let raw_start = pair[0] + 1;
        let raw_end = pair[1];
        let raw_slice = &line.text[raw_start..raw_end];
        let raw = unescape_pipes(raw_slice.trim());
        cells.push(SheetCell {
            row: row_1based,
            col,
            raw,
            span: Span {
                start: line.start + raw_start,
                end: line.start + raw_end,
            },
        });
    }
    cells
}

fn is_escaped(bytes: &[u8], pos: usize) -> bool {
    let mut backslashes = 0usize;
    let mut k = pos;
    while k > 0 && bytes[k - 1] == b'\\' {
        backslashes += 1;
        k -= 1;
    }
    backslashes % 2 == 1
}

fn unescape_pipes(s: &str) -> String {
    s.replace("\\|", "|")
}

fn parse_kv_lines(body: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in body.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = t.split_once(':') {
            map.insert(k.trim().to_owned(), unquote(v.trim()).to_owned());
        }
    }
    map
}

fn parse_list_or_scalar(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        trimmed[1..trimmed.len() - 1]
            .split(',')
            .map(|s| unquote(s.trim()).to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    } else if trimmed.is_empty() {
        Vec::new()
    } else {
        vec![unquote(trimmed).to_owned()]
    }
}

fn parse_chart_block(body: &str, attrs: Attrs, span: Span, ids: &mut IdGen) -> ChartBlock {
    let mut kv = parse_kv_lines(body);
    let id = attrs.id.unwrap_or_else(|| ids.next_chart());
    let title = attrs
        .kv
        .get("title")
        .cloned()
        .or_else(|| kv.remove("title"));
    let chart_type = attrs
        .kv
        .get("type")
        .cloned()
        .or_else(|| kv.remove("type"))
        .unwrap_or_else(|| "column".to_owned());
    let source = kv.remove("source");
    let x = kv.remove("x");
    let y = kv
        .remove("y")
        .map(|s| parse_list_or_scalar(&s))
        .unwrap_or_default();
    let mut options = attrs.kv;
    options.remove("title");
    options.remove("type");
    options.extend(kv);

    ChartBlock {
        id,
        title,
        chart_type,
        source,
        x,
        y,
        options,
        span,
    }
}

fn parse_plot_block(body: &str, attrs: Attrs, span: Span, ids: &mut IdGen) -> PlotBlock {
    let mut kv = parse_kv_lines(body);
    let id = attrs.id.unwrap_or_else(|| ids.next_plot());
    let title = attrs
        .kv
        .get("title")
        .cloned()
        .or_else(|| kv.remove("title"));
    let domain = kv.remove("domain").and_then(|s| parse_domain(&s));

    let mut expressions = Vec::new();
    let mut rest = BTreeMap::new();
    for (k, v) in kv {
        if k == "y"
            || k == "expr"
            || (k.starts_with('y') && k[1..].chars().all(|c| c.is_ascii_digit()))
        {
            expressions.push(v);
        } else {
            rest.insert(k, v);
        }
    }

    let mut options = attrs.kv;
    options.remove("title");
    options.extend(rest);

    PlotBlock {
        id,
        title,
        expressions,
        domain,
        options,
        span,
    }
}

fn parse_domain(raw: &str) -> Option<(f64, f64)> {
    let inner = raw.trim().trim_start_matches('[').trim_end_matches(']');
    let (a, b) = inner.split_once(',')?;
    let lo = a.trim().parse::<f64>().ok()?;
    let hi = b.trim().parse::<f64>().ok()?;
    Some((lo, hi))
}

fn parse_diagram_block(body: &str, attrs: Attrs, span: Span, ids: &mut IdGen) -> DiagramBlock {
    let id = attrs.id.unwrap_or_else(|| ids.next_diagram());
    let title = attrs.kv.get("title").cloned();
    let diagram_type = attrs
        .kv
        .get("type")
        .cloned()
        .unwrap_or_else(|| "flowchart".to_owned());
    DiagramBlock {
        id,
        title,
        diagram_type,
        body: body.trim().to_owned(),
        span,
    }
}

fn parse_references_block(
    body: &str,
    attrs: Attrs,
    span: Span,
    ids: &mut IdGen,
) -> ReferencesBlock {
    let id = attrs.id.unwrap_or_else(|| ids.next_refs());
    let title = attrs.kv.get("title").cloned();
    let mut entries = Vec::new();
    for raw_line in body.lines() {
        let mut t = raw_line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            t = rest.trim();
        }
        if let Some(after_bracket) = t.strip_prefix('[')
            && let Some(close) = after_bracket.find(']')
        {
            let key = after_bracket[..close].trim().trim_start_matches('@');
            let val = after_bracket[close + 1..]
                .trim()
                .trim_start_matches(':')
                .trim();
            let val = unquote(val);
            if !key.is_empty() && !val.is_empty() {
                entries.push((key.to_owned(), val.to_owned()));
                continue;
            }
        }
        if let Some((k, v)) = t.split_once(':') {
            let key = k.trim().trim_start_matches('@');
            let val = unquote(v.trim());
            if !key.is_empty() && !val.is_empty() {
                entries.push((key.to_owned(), val.to_owned()));
            }
        }
    }
    ReferencesBlock {
        id,
        title,
        entries,
        span,
    }
}

fn parse_display_math(source: &str, lines: &[Line<'_>], idx: &mut usize) -> Block {
    let open = lines[*idx];
    let trimmed = open.text.trim();
    let after_open = trimmed.strip_prefix("$$").unwrap_or("").trim_start();

    if let Some(close_pos) = after_open.find("$$") {
        let body = after_open[..close_pos].trim().to_owned();
        let after_close = after_open[close_pos + 2..].trim();
        let (_, attrs) = split_trailing_attrs(after_close);
        *idx += 1;
        return Block::MathDisplay {
            syntax: MathSyntax::Latex,
            body,
            id: attrs.and_then(|a| a.id),
            span: Span {
                start: open.start,
                end: open.end,
            },
        };
    }

    let body_start_idx = *idx + 1;
    let mut close_idx = None;
    let mut id = None;
    for (offset, line) in lines[body_start_idx..].iter().enumerate() {
        let t = line.text.trim();
        if let Some(after) = t.strip_prefix("$$") {
            let (_, attrs) = split_trailing_attrs(after.trim());
            id = attrs.and_then(|a| a.id);
            close_idx = Some(body_start_idx + offset);
            break;
        }
    }

    let end_idx = close_idx.unwrap_or(lines.len());
    let body = lines[body_start_idx..end_idx]
        .iter()
        .map(|l| l.text)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned();
    let end_byte = close_idx
        .map(|ci| lines[ci].end)
        .unwrap_or_else(|| lines.last().map(|l| l.end).unwrap_or(open.end));
    *idx = close_idx.map(|ci| ci + 1).unwrap_or(lines.len());

    Block::MathDisplay {
        syntax: MathSyntax::Latex,
        body,
        id,
        span: Span {
            start: open.start,
            end: end_byte.min(source.len()),
        },
    }
}

fn parse_slide_block(source: &str, lines: &[Line<'_>], idx: &mut usize, ids: &mut IdGen) -> Block {
    let open = lines[*idx];
    let after = open
        .text
        .trim()
        .strip_prefix(":::slide")
        .unwrap_or("")
        .trim();
    let attrs = split_trailing_attrs(after).1.unwrap_or_default();
    let id = attrs.id.unwrap_or_else(|| ids.next_slide());
    let layout = attrs
        .kv
        .get("layout")
        .cloned()
        .unwrap_or_else(|| "default".to_owned());
    let explicit_title = attrs.kv.get("title").cloned();

    *idx += 1;
    let mut inner_blocks = Vec::new();
    let mut notes_chunks = Vec::new();
    let mut end_byte = open.end;

    while *idx < lines.len() {
        let cur = lines[*idx];
        let trimmed = cur.text.trim();
        if trimmed == ":::" {
            end_byte = cur.end;
            *idx += 1;
            break;
        }
        if trimmed.starts_with(":::notes") {
            *idx += 1;
            let mut note_lines = Vec::new();
            while *idx < lines.len() {
                let nl = lines[*idx];
                if nl.text.trim() == ":::" {
                    end_byte = nl.end;
                    *idx += 1;
                    break;
                }
                note_lines.push(nl.text);
                end_byte = nl.end;
                *idx += 1;
            }
            let joined = note_lines.join("\n").trim().to_owned();
            if !joined.is_empty() {
                notes_chunks.push(joined);
            }
            continue;
        }
        let parsed = parse_blocks(source, lines, idx, ids, true);
        if let Some(last) = parsed.last() {
            end_byte = block_span(last).end;
        }
        inner_blocks.extend(parsed);
    }

    let title = explicit_title.or_else(|| {
        inner_blocks.iter().find_map(|b| match b {
            Block::Heading { text, .. } => Some(text.clone()),
            _ => None,
        })
    });
    let notes = (!notes_chunks.is_empty()).then(|| notes_chunks.join("\n\n"));

    Block::Slide(SlideBlock {
        id,
        layout,
        title,
        blocks: inner_blocks,
        notes,
        span: Span {
            start: open.start,
            end: end_byte.min(source.len()),
        },
    })
}

fn block_span(block: &Block) -> Span {
    match block {
        Block::Heading { span, .. }
        | Block::Paragraph { span, .. }
        | Block::MathDisplay { span, .. }
        | Block::CodeBlock { span, .. }
        | Block::ThematicBreak { span } => *span,
        Block::Sheet(b) => b.span,
        Block::Chart(b) => b.span,
        Block::Plot(b) => b.span,
        Block::Diagram(b) => b.span,
        Block::Slide(b) => b.span,
        Block::References(b) => b.span,
    }
}

fn parse_heading_line(line: Line<'_>) -> Option<Block> {
    let trimmed_start = line.text.trim_start();
    let hashes = trimmed_start.chars().take_while(|&c| c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let after_hashes = &trimmed_start[hashes..];
    if !after_hashes.starts_with(' ') && !after_hashes.starts_with('\t') {
        return None;
    }
    let content = after_hashes.trim_start();
    let (clean_text, attrs_opt) = split_trailing_attrs(content);
    let clean_text = clean_text.trim_end();
    let lead_delta =
        line.text.len() - trimmed_start.len() + hashes + (after_hashes.len() - content.len());
    let text_base_offset = line.start + lead_delta;
    let inlines = parse_inlines(clean_text, text_base_offset);

    let (id, slide_marker) = match attrs_opt {
        Some(attrs) => (attrs.id, attrs.classes.iter().any(|c| c == "slide")),
        None => (None, false),
    };

    Some(Block::Heading {
        level: hashes as u8,
        text: clean_text.to_owned(),
        inlines,
        id,
        slide_marker,
        span: Span {
            start: line.start,
            end: line.end,
        },
    })
}

fn is_thematic_break(trimmed: &str) -> bool {
    let chars: Vec<char> = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() < 3 {
        return false;
    }
    let first = chars[0];
    (first == '-' || first == '*' || first == '_') && chars.iter().all(|&c| c == first)
}

fn starts_block_interrupt(trimmed: &str, stop_on_slide_end: bool) -> bool {
    if trimmed.is_empty() {
        return true;
    }
    if stop_on_slide_end && (trimmed == ":::" || trimmed.starts_with(":::notes")) {
        return true;
    }
    parse_fence_open(trimmed).is_some()
        || trimmed.starts_with("$$")
        || (!stop_on_slide_end && trimmed.starts_with(":::slide"))
        || is_heading_prefix(trimmed)
        || is_thematic_break(trimmed)
}

fn is_heading_prefix(trimmed: &str) -> bool {
    let hashes = trimmed.chars().take_while(|&c| c == '#').count();
    (1..=6).contains(&hashes)
        && trimmed[hashes..]
            .chars()
            .next()
            .is_some_and(|c| c == ' ' || c == '\t')
}

fn parse_paragraph(
    source: &str,
    lines: &[Line<'_>],
    idx: &mut usize,
    stop_on_slide_end: bool,
) -> Block {
    let start_byte = lines[*idx].start;
    let mut end_byte = lines[*idx].end;
    *idx += 1;
    while *idx < lines.len() {
        let next = lines[*idx];
        if starts_block_interrupt(next.text.trim(), stop_on_slide_end) {
            break;
        }
        end_byte = next.end;
        *idx += 1;
    }
    let raw = &source[start_byte..end_byte];
    let inlines = parse_inlines(raw, start_byte);
    Block::Paragraph {
        raw: raw.to_owned(),
        inlines,
        span: Span {
            start: start_byte,
            end: end_byte,
        },
    }
}

/// Parses reactive expressions `{{...}}`, inline LaTeX `$...$`, cross-refs `@tbl:id`, citations `[@key]`,
/// and inline code spans while skipping escaped delimiters.
pub fn parse_inlines(text: &str, base_offset: usize) -> Vec<Inline> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut plain_start = 0usize;
    let mut i = 0usize;

    let flush_plain = |out: &mut Vec<Inline>, start: usize, end: usize| {
        if start < end {
            push_plain(out, &text[start..end]);
        }
    };

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }

        // Inline code span `...`
        if bytes[i] == b'`' {
            let ticks = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if let Some(close) = find_closing_ticks(bytes, i + ticks, ticks) {
                flush_plain(&mut out, plain_start, i);
                out.push(Inline::Code(text[i + ticks..close].to_owned()));
                i = close + ticks;
                plain_start = i;
                continue;
            }
            i += ticks;
            continue;
        }

        // Reactive expression {{ ... | fmt }}
        if bytes[i..].starts_with(b"{{")
            && let Some(close) = find_closing_expr(text, i + 2)
        {
            flush_plain(&mut out, plain_start, i);
            let raw_full = &text[i..close + 2];
            let inner = text[i + 2..close].trim();
            let (expr, format) = split_expr_format(inner);
            out.push(Inline::Expr {
                raw: raw_full.to_owned(),
                expr,
                format,
                span: Span {
                    start: base_offset + i,
                    end: base_offset + close + 2,
                },
            });
            i = close + 2;
            plain_start = i;
            continue;
        }

        // Inline math $...$
        if bytes[i] == b'$'
            && !bytes[i..].starts_with(b"$$")
            && let Some(close) = find_closing_inline_math(text, i)
        {
            flush_plain(&mut out, plain_start, i);
            out.push(Inline::MathInline {
                body: text[i + 1..close].to_owned(),
                span: Span {
                    start: base_offset + i,
                    end: base_offset + close + 1,
                },
            });
            i = close + 1;
            plain_start = i;
            continue;
        }

        // Citation [@key]
        if bytes[i..].starts_with(b"[@")
            && let Some((key, close)) = parse_citation(text, i)
        {
            flush_plain(&mut out, plain_start, i);
            out.push(Inline::Citation {
                key,
                span: Span {
                    start: base_offset + i,
                    end: base_offset + close + 1,
                },
            });
            i = close + 1;
            plain_start = i;
            continue;
        }

        // Cross-reference @tbl:id / @fig:id / @eq:id / @sec:id
        if bytes[i] == b'@'
            && (i == 0 || !is_ident_char(bytes[i - 1]))
            && let Some((kind, id, end)) = parse_cross_ref(text, i)
        {
            flush_plain(&mut out, plain_start, i);
            out.push(Inline::CrossRef {
                kind,
                id,
                span: Span {
                    start: base_offset + i,
                    end: base_offset + end,
                },
            });
            i = end;
            plain_start = i;
            continue;
        }

        let ch_len = text[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        i += ch_len;
    }

    flush_plain(&mut out, plain_start, text.len());
    out
}

fn push_plain(out: &mut Vec<Inline>, slice: &str) {
    if slice.is_empty() {
        return;
    }
    if let Some(Inline::Text(prev)) = out.last_mut() {
        prev.push_str(slice);
    } else {
        out.push(Inline::Text(slice.to_owned()));
    }
}

fn find_closing_ticks(bytes: &[u8], mut pos: usize, ticks: usize) -> Option<usize> {
    while pos < bytes.len() {
        if bytes[pos] == b'`' {
            let run = bytes[pos..].iter().take_while(|&&b| b == b'`').count();
            if run == ticks {
                return Some(pos);
            }
            pos += run;
        } else {
            pos += 1;
        }
    }
    None
}

fn find_closing_expr(text: &str, mut pos: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut quote: Option<u8> = None;
    while pos + 1 < bytes.len() {
        let b = bytes[pos];
        if b == b'\n' {
            return None;
        }
        if let Some(q) = quote {
            if b == b'\\' && pos + 1 < bytes.len() {
                pos += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            pos += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            pos += 1;
            continue;
        }
        if bytes[pos..].starts_with(b"}}") {
            return Some(pos);
        }
        pos += 1;
    }
    None
}

fn split_expr_format(inner: &str) -> (String, Option<FormatSpec>) {
    let bytes = inner.as_bytes();
    let mut quote: Option<u8> = None;
    let mut paren = 0usize;
    let mut last_pipe = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'|' if paren == 0 => last_pipe = Some(i),
            _ => {}
        }
        i += 1;
    }
    if let Some(pipe_pos) = last_pipe {
        let lhs = inner[..pipe_pos].trim();
        let rhs = inner[pipe_pos + 1..].trim();
        if let Some(fmt) = FormatSpec::parse(rhs) {
            return (lhs.to_owned(), Some(fmt));
        }
    }
    (inner.trim().to_owned(), None)
}

fn find_closing_inline_math(text: &str, open: usize) -> Option<usize> {
    let rest = &text[open + 1..];
    let first_ch = rest.chars().next()?;
    if first_ch.is_whitespace() || first_ch == '$' {
        return None;
    }
    let bytes = text.as_bytes();
    let mut i = open + 1;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' || b == b'\r' {
            return None;
        }
        if b == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if b == b'$' {
            let prev_char = text[..i].chars().next_back()?;
            let after = bytes.get(i + 1).copied();
            if !prev_char.is_whitespace()
                && after != Some(b'$')
                && !after.is_some_and(|c| c.is_ascii_digit())
            {
                return Some(i);
            }
            return None;
        }
        i += 1;
    }
    None
}

fn parse_citation(text: &str, start: usize) -> Option<(String, usize)> {
    let close_rel = text[start + 2..].find(']')?;
    let key = &text[start + 2..start + 2 + close_rel];
    if key.is_empty() || key.contains('\n') {
        return None;
    }
    Some((key.trim().to_owned(), start + 2 + close_rel))
}

fn parse_cross_ref(text: &str, start: usize) -> Option<(RefKind, String, usize)> {
    let after_at = &text[start + 1..];
    let (kind, prefix_len) = if after_at.starts_with("tbl:") {
        (RefKind::Table, 4)
    } else if after_at.starts_with("fig:") {
        (RefKind::Figure, 4)
    } else if after_at.starts_with("eq:") {
        (RefKind::Equation, 3)
    } else if after_at.starts_with("sec:") {
        (RefKind::Section, 4)
    } else {
        return None;
    };

    let id_slice = &after_at[prefix_len..];
    let mut id_len = 0usize;
    for b in id_slice.bytes() {
        if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.' {
            id_len += 1;
        } else {
            break;
        }
    }
    if id_len == 0 {
        return None;
    }
    let id_trimmed = id_slice[..id_len].trim_end_matches('.');
    if id_trimmed.is_empty() {
        return None;
    }
    let end = start + 1 + prefix_len + id_trimmed.len();
    Some((kind, id_trimmed.to_owned(), end))
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'@'
}
