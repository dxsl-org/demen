//! Rich Markdown prose chunking and inline formatting parser shared across PDF, HTML, DOCX, and PPTX exporters,
//! plus lightweight Unicode math formatting for inline `$...$` expressions.

use crate::ast::Inline;
use crate::calc::EvaluatedDocument;

/// A single styled inline run inside a paragraph, list item, or blockquote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichSpan {
    Plain(String),
    Bold(String),
    Italic(String),
    BoldItalic(String),
    Code(String),
    Link {
        label: String,
        url: String,
    },
    /// Raw LaTeX body extracted from `$...$`.
    MathInline(String),
}

/// Block-level structure extracted from a `.demen` `Block::Paragraph`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProseChunk {
    Paragraph(Vec<RichSpan>),
    BulletList(Vec<Vec<RichSpan>>),
    OrderedList(Vec<Vec<RichSpan>>),
    Blockquote(Vec<Vec<RichSpan>>),
    Image { alt: String, target: String },
}

#[derive(Debug, Clone)]
enum PreToken {
    Text(String),
    Code(String),
    Math(String),
}

/// Formats inline LaTeX math into readable Unicode typography for plain-text/Markdown contexts.
pub fn format_inline_math_unicode(latex: &str) -> String {
    let mut s = latex.trim().to_owned();
    if s.is_empty() {
        return s;
    }

    // Strip \text{...} / \mathrm{...} / \mathbf{...} wrappers cleanly
    for macro_name in ["\\text{", "\\mathrm{", "\\mathbf{", "\\mathit{"] {
        while let Some(pos) = s.find(macro_name) {
            if let Some(end) = find_matching_brace(&s, pos + macro_name.len() - 1) {
                let inner = s[pos + macro_name.len()..end].to_owned();
                s.replace_range(pos..=end, &inner);
            } else {
                break;
            }
        }
    }

    // \frac{a}{b} -> (a)/(b)
    while let Some(pos) = s.find("\\frac{") {
        let open1 = pos + "\\frac".len();
        if let Some(close1) = find_matching_brace(&s, open1) {
            let num = s[open1 + 1..close1].trim().to_owned();
            let rest_start = close1 + 1;
            if s[rest_start..].starts_with('{')
                && let Some(close2) = find_matching_brace(&s, rest_start)
            {
                let den = s[rest_start + 1..close2].trim().to_owned();
                let repl = format!("({num})/({den})");
                s.replace_range(pos..=close2, &repl);
                continue;
            }
        }
        break;
    }

    // \sqrt{x} -> √(x)
    while let Some(pos) = s.find("\\sqrt{") {
        let open = pos + "\\sqrt".len();
        if let Some(close) = find_matching_brace(&s, open) {
            let inner = s[open + 1..close].trim().to_owned();
            let repl = format!("√({inner})");
            s.replace_range(pos..=close, &repl);
        } else {
            break;
        }
    }

    // Longest commands first so \Rightarrow precedes \rightarrow, etc.
    const SYMBOLS: &[(&str, &str)] = &[
        ("\\Leftrightarrow", "⇔"),
        ("\\leftrightarrow", "↔"),
        ("\\Rightarrow", "⇒"),
        ("\\rightarrow", "→"),
        ("\\Leftarrow", "⇐"),
        ("\\leftarrow", "←"),
        ("\\varepsilon", "ε"),
        ("\\vartheta", "ϑ"),
        ("\\varphi", "φ"),
        ("\\partial", "∂"),
        ("\\approx", "≈"),
        ("\\propto", "∝"),
        ("\\subset", "⊂"),
        ("\\supset", "⊃"),
        ("\\subseteq", "⊆"),
        ("\\supseteq", "⊇"),
        ("\\forall", "∀"),
        ("\\exists", "∃"),
        ("\\infty", "∞"),
        ("\\nabla", "∇"),
        ("\\times", "×"),
        ("\\notin", "∉"),
        ("\\equiv", "≡"),
        ("\\cdot", "·"),
        ("\\cdots", "⋯"),
        ("\\ldots", "…"),
        ("\\dots", "…"),
        ("\\sqrt", "√"),
        ("\\prod", "∏"),
        ("\\sum", "∑"),
        ("\\int", "∫"),
        ("\\neq", "≠"),
        ("\\neq", "≠"),
        ("\\leq", "≤"),
        ("\\geq", "≥"),
        ("\\le", "≤"),
        ("\\ge", "≥"),
        ("\\pm", "±"),
        ("\\mp", "∓"),
        ("\\div", "÷"),
        ("\\in", "∈"),
        ("\\to", "→"),
        ("\\cup", "∪"),
        ("\\cap", "∩"),
        ("\\emptyset", "∅"),
        ("\\deg", "°"),
        ("\\Alpha", "Α"),
        ("\\Beta", "Β"),
        ("\\Gamma", "Γ"),
        ("\\Delta", "Δ"),
        ("\\Theta", "Θ"),
        ("\\Lambda", "Λ"),
        ("\\Xi", "Ξ"),
        ("\\Pi", "Π"),
        ("\\Sigma", "Σ"),
        ("\\Phi", "Φ"),
        ("\\Psi", "Ψ"),
        ("\\Omega", "Ω"),
        ("\\alpha", "α"),
        ("\\beta", "β"),
        ("\\gamma", "γ"),
        ("\\delta", "δ"),
        ("\\epsilon", "ε"),
        ("\\zeta", "ζ"),
        ("\\eta", "η"),
        ("\\theta", "θ"),
        ("\\iota", "ι"),
        ("\\kappa", "κ"),
        ("\\lambda", "λ"),
        ("\\mu", "μ"),
        ("\\nu", "ν"),
        ("\\xi", "ξ"),
        ("\\pi", "π"),
        ("\\rho", "ρ"),
        ("\\sigma", "σ"),
        ("\\tau", "τ"),
        ("\\upsilon", "υ"),
        ("\\phi", "φ"),
        ("\\chi", "χ"),
        ("\\psi", "ψ"),
        ("\\omega", "ω"),
        ("\\,", " "),
        ("\\;", " "),
        ("\\!", ""),
        ("\\left", ""),
        ("\\right", ""),
    ];

    for &(cmd, uni) in SYMBOLS {
        if s.contains(cmd) {
            s = replace_latex_command(&s, cmd, uni);
        }
    }

    // Superscripts and subscripts: ^{...}, ^x, _{...}, _x
    let s = apply_scripts(&s);
    // Collapse repeated spaces
    let mut cleaned = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(ch);
            prev_space = false;
        }
    }
    cleaned.trim().to_owned()
}

fn replace_latex_command(input: &str, cmd: &str, replacement: &str) -> String {
    let is_alpha_cmd = cmd.chars().last().is_some_and(|c| c.is_ascii_alphabetic());
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(cmd) {
        let after = pos + cmd.len();
        let next_is_alpha = is_alpha_cmd
            && rest[after..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic());
        if next_is_alpha {
            out.push_str(&rest[..after]);
            rest = &rest[after..];
        } else {
            out.push_str(&rest[..pos]);
            out.push_str(replacement);
            rest = &rest[after..];
        }
    }
    out.push_str(rest);
    out
}

fn find_matching_brace(s: &str, open_idx: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.get(open_idx) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    for (i, &b) in bytes.iter().enumerate().skip(open_idx) {
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn to_superscript(ch: char) -> Option<char> {
    match ch {
        '0' => Some('⁰'),
        '1' => Some('¹'),
        '2' => Some('²'),
        '3' => Some('³'),
        '4' => Some('⁴'),
        '5' => Some('⁵'),
        '6' => Some('⁶'),
        '7' => Some('⁷'),
        '8' => Some('⁸'),
        '9' => Some('⁹'),
        '+' => Some('⁺'),
        '-' => Some('⁻'),
        '=' => Some('⁼'),
        '(' => Some('⁽'),
        ')' => Some('⁾'),
        'n' => Some('ⁿ'),
        'i' => Some('ⁱ'),
        _ => None,
    }
}

fn to_subscript(ch: char) -> Option<char> {
    match ch {
        '0' => Some('₀'),
        '1' => Some('₁'),
        '2' => Some('₂'),
        '3' => Some('₃'),
        '4' => Some('₄'),
        '5' => Some('₅'),
        '6' => Some('₆'),
        '7' => Some('₇'),
        '8' => Some('₈'),
        '9' => Some('₉'),
        '+' => Some('₊'),
        '-' => Some('₋'),
        '=' => Some('₌'),
        '(' => Some('₍'),
        ')' => Some('₎'),
        'a' => Some('ₐ'),
        'e' => Some('ₑ'),
        'i' => Some('ᵢ'),
        'n' => Some('ₙ'),
        'o' => Some('ₒ'),
        't' => Some('ₜ'),
        'x' => Some('ₓ'),
        _ => None,
    }
}

fn apply_scripts(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let (byte_pos, ch) = chars[i];
        if (ch == '^' || ch == '_') && i + 1 < chars.len() {
            let is_sup = ch == '^';
            let (next_byte, next_ch) = chars[i + 1];
            if next_ch == '{'
                && let Some(close_byte) = find_matching_brace(input, next_byte)
            {
                let inner = &input[next_byte + 1..close_byte];
                let mapped: Option<String> = inner
                    .chars()
                    .map(|c| {
                        if is_sup {
                            to_superscript(c)
                        } else {
                            to_subscript(c)
                        }
                    })
                    .collect();
                if let Some(m) = mapped {
                    out.push_str(&m);
                } else {
                    out.push(ch);
                    out.push('(');
                    out.push_str(inner);
                    out.push(')');
                }
                while i < chars.len() && chars[i].0 <= close_byte {
                    i += 1;
                }
                continue;
            }
            if let Some(m) = if is_sup {
                to_superscript(next_ch)
            } else {
                to_subscript(next_ch)
            } {
                out.push(m);
                i += 2;
                continue;
            }
        }
        let _ = byte_pos;
        out.push(ch);
        i += 1;
    }
    out
}

/// Parses a `Block::Paragraph`'s AST `inlines` (resolved against `eval`) into structured
/// rich prose chunks (`Paragraph`, `BulletList`, `OrderedList`, `Blockquote`, `Image`).
pub fn parse_paragraph_chunks(inlines: &[Inline], eval: &EvaluatedDocument) -> Vec<ProseChunk> {
    let pre = flatten_inlines_to_pre_tokens(inlines, eval);
    let lines = split_pre_tokens_into_lines(pre);

    let mut chunks: Vec<ProseChunk> = Vec::new();
    let mut para_buf: Vec<RichSpan> = Vec::new();
    let mut bullet_buf: Vec<Vec<RichSpan>> = Vec::new();
    let mut ordered_buf: Vec<Vec<RichSpan>> = Vec::new();
    let mut quote_buf: Vec<Vec<RichSpan>> = Vec::new();

    let flush_all = |chunks: &mut Vec<ProseChunk>,
                     para_buf: &mut Vec<RichSpan>,
                     bullet_buf: &mut Vec<Vec<RichSpan>>,
                     ordered_buf: &mut Vec<Vec<RichSpan>>,
                     quote_buf: &mut Vec<Vec<RichSpan>>| {
        if !para_buf.is_empty() {
            chunks.push(ProseChunk::Paragraph(std::mem::take(para_buf)));
        }
        if !bullet_buf.is_empty() {
            chunks.push(ProseChunk::BulletList(std::mem::take(bullet_buf)));
        }
        if !ordered_buf.is_empty() {
            chunks.push(ProseChunk::OrderedList(std::mem::take(ordered_buf)));
        }
        if !quote_buf.is_empty() {
            chunks.push(ProseChunk::Blockquote(std::mem::take(quote_buf)));
        }
    };

    for line_tokens in lines {
        if line_is_empty(&line_tokens) {
            flush_all(
                &mut chunks,
                &mut para_buf,
                &mut bullet_buf,
                &mut ordered_buf,
                &mut quote_buf,
            );
            continue;
        }

        let (kind, cleaned_tokens) = classify_line(line_tokens);
        let (images, stripped_tokens) = extract_images_from_tokens(cleaned_tokens);
        let spans = parse_rich_spans(&stripped_tokens);
        let has_text = spans_have_non_ws(&spans);

        if has_text {
            match kind {
                LineKind::Bullet => {
                    if !para_buf.is_empty() {
                        chunks.push(ProseChunk::Paragraph(std::mem::take(&mut para_buf)));
                    }
                    if !ordered_buf.is_empty() {
                        chunks.push(ProseChunk::OrderedList(std::mem::take(&mut ordered_buf)));
                    }
                    if !quote_buf.is_empty() {
                        chunks.push(ProseChunk::Blockquote(std::mem::take(&mut quote_buf)));
                    }
                    bullet_buf.push(spans);
                }
                LineKind::Ordered => {
                    if !para_buf.is_empty() {
                        chunks.push(ProseChunk::Paragraph(std::mem::take(&mut para_buf)));
                    }
                    if !bullet_buf.is_empty() {
                        chunks.push(ProseChunk::BulletList(std::mem::take(&mut bullet_buf)));
                    }
                    if !quote_buf.is_empty() {
                        chunks.push(ProseChunk::Blockquote(std::mem::take(&mut quote_buf)));
                    }
                    ordered_buf.push(spans);
                }
                LineKind::Quote => {
                    if !para_buf.is_empty() {
                        chunks.push(ProseChunk::Paragraph(std::mem::take(&mut para_buf)));
                    }
                    if !bullet_buf.is_empty() {
                        chunks.push(ProseChunk::BulletList(std::mem::take(&mut bullet_buf)));
                    }
                    if !ordered_buf.is_empty() {
                        chunks.push(ProseChunk::OrderedList(std::mem::take(&mut ordered_buf)));
                    }
                    quote_buf.push(spans);
                }
                LineKind::Normal => {
                    if !bullet_buf.is_empty() {
                        chunks.push(ProseChunk::BulletList(std::mem::take(&mut bullet_buf)));
                    }
                    if !ordered_buf.is_empty() {
                        chunks.push(ProseChunk::OrderedList(std::mem::take(&mut ordered_buf)));
                    }
                    if !quote_buf.is_empty() {
                        chunks.push(ProseChunk::Blockquote(std::mem::take(&mut quote_buf)));
                    }
                    if !para_buf.is_empty() {
                        para_buf.push(RichSpan::Plain(" ".to_owned()));
                    }
                    para_buf.extend(spans);
                }
            }
        }

        if !images.is_empty() {
            flush_all(
                &mut chunks,
                &mut para_buf,
                &mut bullet_buf,
                &mut ordered_buf,
                &mut quote_buf,
            );
            for (alt, target) in images {
                chunks.push(ProseChunk::Image { alt, target });
            }
        }
    }

    flush_all(
        &mut chunks,
        &mut para_buf,
        &mut bullet_buf,
        &mut ordered_buf,
        &mut quote_buf,
    );
    chunks
}

/// Converts a slice of [`RichSpan`]s into plain readable text (stripping Markdown markers).
pub fn rich_spans_to_plain(spans: &[RichSpan]) -> String {
    let mut out = String::new();
    for s in spans {
        match s {
            RichSpan::Plain(t)
            | RichSpan::Bold(t)
            | RichSpan::Italic(t)
            | RichSpan::BoldItalic(t)
            | RichSpan::Code(t) => out.push_str(t),
            RichSpan::Link { label, .. } => out.push_str(label),
            RichSpan::MathInline(m) => out.push_str(&format_inline_math_unicode(m)),
        }
    }
    out
}

fn flatten_inlines_to_pre_tokens(inlines: &[Inline], eval: &EvaluatedDocument) -> Vec<PreToken> {
    let mut out: Vec<PreToken> = Vec::new();
    let push_text = |out: &mut Vec<PreToken>, text: &str| {
        if text.is_empty() {
            return;
        }
        if let Some(PreToken::Text(prev)) = out.last_mut() {
            prev.push_str(text);
        } else {
            out.push(PreToken::Text(text.to_owned()));
        }
    };

    for inline in inlines {
        match inline {
            Inline::Text(t) => push_text(&mut out, t),
            Inline::Code(c) => out.push(PreToken::Code(c.clone())),
            Inline::Expr { raw, span, .. } => {
                if let Some(found) = eval.exprs.iter().find(|e| e.span == *span) {
                    push_text(&mut out, &found.formatted);
                } else {
                    push_text(&mut out, raw);
                }
            }
            Inline::MathInline { body, .. } => out.push(PreToken::Math(body.trim().to_owned())),
            Inline::CrossRef { kind, id, .. } => {
                if let Some(target) = eval.resolve_ref(*kind, id) {
                    push_text(&mut out, &target.label);
                } else {
                    push_text(&mut out, &format!("@{id}"));
                }
            }
            Inline::Citation { key, .. } => push_text(&mut out, &eval.format_citation(key)),
        }
    }
    out
}

fn split_pre_tokens_into_lines(tokens: Vec<PreToken>) -> Vec<Vec<PreToken>> {
    let mut lines: Vec<Vec<PreToken>> = vec![Vec::new()];
    for tok in tokens {
        match tok {
            PreToken::Text(text) => {
                let mut parts = text.split('\n');
                if let Some(first) = parts.next()
                    && !first.is_empty()
                {
                    lines
                        .last_mut()
                        .unwrap()
                        .push(PreToken::Text(first.trim_end_matches('\r').to_owned()));
                }
                for part in parts {
                    let clean = part.trim_end_matches('\r').to_owned();
                    let mut next_line = Vec::new();
                    if !clean.is_empty() {
                        next_line.push(PreToken::Text(clean));
                    }
                    lines.push(next_line);
                }
            }
            other => lines.last_mut().unwrap().push(other),
        }
    }
    lines
}

fn line_is_empty(tokens: &[PreToken]) -> bool {
    tokens.iter().all(|t| match t {
        PreToken::Text(s) => s.trim().is_empty(),
        PreToken::Code(s) | PreToken::Math(s) => s.trim().is_empty(),
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Normal,
    Bullet,
    Ordered,
    Quote,
}

fn classify_line(mut tokens: Vec<PreToken>) -> (LineKind, Vec<PreToken>) {
    let Some(PreToken::Text(first)) = tokens.first_mut() else {
        return (LineKind::Normal, tokens);
    };
    let trimmed = first.trim_start();
    if let Some(rest) = trimmed.strip_prefix("- ") {
        *first = rest.to_owned();
        return (LineKind::Bullet, tokens);
    }
    if trimmed.starts_with("* ") && !trimmed.starts_with("**") {
        *first = trimmed[2..].to_owned();
        return (LineKind::Bullet, tokens);
    }
    if let Some(rest) = trimmed.strip_prefix("> ") {
        *first = rest.to_owned();
        return (LineKind::Quote, tokens);
    }
    if trimmed == ">" {
        *first = String::new();
        return (LineKind::Quote, tokens);
    }
    let digits_len = trimmed.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits_len > 0 && trimmed[digits_len..].starts_with(". ") {
        *first = trimmed[digits_len + 2..].to_owned();
        return (LineKind::Ordered, tokens);
    }
    (LineKind::Normal, tokens)
}

fn extract_images_from_tokens(tokens: Vec<PreToken>) -> (Vec<(String, String)>, Vec<PreToken>) {
    let mut images = Vec::new();
    let mut cleaned = Vec::with_capacity(tokens.len());
    for tok in tokens {
        match tok {
            PreToken::Text(t) => {
                let (mut found, stripped) = crate::slides::extract_markdown_images(&t);
                images.append(&mut found);
                if !stripped.is_empty() {
                    cleaned.push(PreToken::Text(stripped));
                }
            }
            other => cleaned.push(other),
        }
    }
    (images, cleaned)
}

fn spans_have_non_ws(spans: &[RichSpan]) -> bool {
    spans.iter().any(|s| match s {
        RichSpan::Plain(t)
        | RichSpan::Bold(t)
        | RichSpan::Italic(t)
        | RichSpan::BoldItalic(t)
        | RichSpan::Code(t)
        | RichSpan::MathInline(t) => !t.trim().is_empty(),
        RichSpan::Link { label, url } => !label.trim().is_empty() || !url.trim().is_empty(),
    })
}

fn parse_rich_spans(tokens: &[PreToken]) -> Vec<RichSpan> {
    let mut out = Vec::new();
    for tok in tokens {
        match tok {
            PreToken::Code(c) => out.push(RichSpan::Code(c.clone())),
            PreToken::Math(m) => out.push(RichSpan::MathInline(m.clone())),
            PreToken::Text(t) => parse_inline_markdown_str(t, &mut out),
        }
    }
    out
}

fn parse_inline_markdown_str(input: &str, out: &mut Vec<RichSpan>) {
    let mut rest = input;
    let mut plain = String::new();

    let flush_plain = |plain: &mut String, out: &mut Vec<RichSpan>| {
        if !plain.is_empty() {
            out.push(RichSpan::Plain(std::mem::take(plain)));
        }
    };

    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("***")
            && let Some(end) = after.find("***")
            && end > 0
        {
            flush_plain(&mut plain, out);
            out.push(RichSpan::BoldItalic(after[..end].to_owned()));
            rest = &after[end + 3..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && end > 0
        {
            flush_plain(&mut plain, out);
            out.push(RichSpan::Bold(after[..end].to_owned()));
            rest = &after[end + 2..];
            continue;
        }
        if let Some(after) = rest.strip_prefix('*')
            && !after.starts_with('*')
            && !after.starts_with(char::is_whitespace)
            && let Some(end) = after.find('*')
            && end > 0
            && !after[..end].ends_with(char::is_whitespace)
        {
            flush_plain(&mut plain, out);
            out.push(RichSpan::Italic(after[..end].to_owned()));
            rest = &after[end + 1..];
            continue;
        }
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
            && end > 0
        {
            flush_plain(&mut plain, out);
            out.push(RichSpan::Code(after[..end].to_owned()));
            rest = &after[end + 1..];
            continue;
        }
        if rest.starts_with('[')
            && !rest.starts_with("[@")
            && let Some((label, url, consumed)) = parse_md_link(rest)
        {
            flush_plain(&mut plain, out);
            out.push(RichSpan::Link { label, url });
            rest = &rest[consumed..];
            continue;
        }

        let ch = rest.chars().next().unwrap();
        plain.push(ch);
        rest = &rest[ch.len_utf8()..];
    }

    flush_plain(&mut plain, out);
}

fn parse_md_link(input: &str) -> Option<(String, String, usize)> {
    let rest = input.strip_prefix('[')?;
    let close_bracket = rest.find("](")?;
    let label = &rest[..close_bracket];
    if label.is_empty() || label.contains('\n') || label.contains('[') {
        return None;
    }
    let after = &rest[close_bracket + 2..];
    let close_paren = after.find(')')?;
    let url = after[..close_paren].trim();
    if url.is_empty() || url.contains('\n') {
        return None;
    }
    let consumed = 1 + close_bracket + 2 + close_paren + 1;
    Some((label.to_owned(), url.to_owned(), consumed))
}
