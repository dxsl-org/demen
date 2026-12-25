//! Pure-Rust translator from common LaTeX math syntax into Typst math syntax.

/// Translates LaTeX math markup into equivalent Typst math expression markup.
pub fn latex_to_typst(input: &str) -> String {
    let tokens = tokenize(input);
    let mut pos = 0usize;
    let out = convert_seq(&tokens, &mut pos, false, false);
    clean_spaces(&out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Cmd(String),
    Text(char),
    Space,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Sub,
    Sup,
    Amp,
    RowBreak,
}

fn tokenize(input: &str) -> Vec<Tok> {
    let chars: Vec<char> = input.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            out.push(Tok::Space);
            continue;
        }
        match ch {
            '{' => {
                out.push(Tok::LBrace);
                i += 1;
            }
            '}' => {
                out.push(Tok::RBrace);
                i += 1;
            }
            '[' => {
                out.push(Tok::LBracket);
                i += 1;
            }
            ']' => {
                out.push(Tok::RBracket);
                i += 1;
            }
            '_' => {
                out.push(Tok::Sub);
                i += 1;
            }
            '^' => {
                out.push(Tok::Sup);
                i += 1;
            }
            '&' => {
                out.push(Tok::Amp);
                i += 1;
            }
            '\\' => {
                i += 1;
                if i >= chars.len() {
                    break;
                }
                let next = chars[i];
                if next == '\\' {
                    // Optional [len] after \\ ignored cleanly
                    i += 1;
                    out.push(Tok::RowBreak);
                } else if next.is_ascii_alphabetic() {
                    let start = i;
                    while i < chars.len() && chars[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let name: String = chars[start..i].iter().collect();
                    out.push(Tok::Cmd(name));
                } else {
                    out.push(Tok::Cmd(next.to_string()));
                    i += 1;
                }
            }
            _ => {
                out.push(Tok::Text(ch));
                i += 1;
            }
        }
    }
    out
}

fn skip_spaces(tokens: &[Tok], pos: &mut usize) {
    while matches!(tokens.get(*pos), Some(Tok::Space)) {
        *pos += 1;
    }
}

fn read_braced_raw(tokens: &[Tok], pos: &mut usize) -> String {
    skip_spaces(tokens, pos);
    if !matches!(tokens.get(*pos), Some(Tok::LBrace)) {
        return read_single_raw(tokens, pos);
    }
    *pos += 1;
    let mut depth = 1usize;
    let mut out = String::new();
    while *pos < tokens.len() && depth > 0 {
        match &tokens[*pos] {
            Tok::LBrace => {
                depth += 1;
                out.push('{');
            }
            Tok::RBrace => {
                depth -= 1;
                if depth > 0 {
                    out.push('}');
                }
            }
            Tok::Space => out.push(' '),
            Tok::Text(c) => out.push(*c),
            Tok::Cmd(c) => {
                out.push('\\');
                out.push_str(c);
            }
            Tok::Sub => out.push('_'),
            Tok::Sup => out.push('^'),
            Tok::Amp => out.push('&'),
            Tok::RowBreak => out.push_str("\\\\"),
            Tok::LBracket => out.push('['),
            Tok::RBracket => out.push(']'),
        }
        *pos += 1;
    }
    out.trim().to_owned()
}

fn read_single_raw(tokens: &[Tok], pos: &mut usize) -> String {
    match tokens.get(*pos).cloned() {
        Some(Tok::Text(c)) => {
            *pos += 1;
            c.to_string()
        }
        Some(Tok::Cmd(c)) => {
            *pos += 1;
            c
        }
        _ => String::new(),
    }
}

fn read_arg_converted(tokens: &[Tok], pos: &mut usize) -> String {
    skip_spaces(tokens, pos);
    match tokens.get(*pos) {
        Some(Tok::LBrace) => {
            *pos += 1;
            convert_seq(tokens, pos, true, false)
        }
        Some(_) => convert_one(tokens, pos),
        None => String::new(),
    }
}

fn read_optional_bracket(tokens: &[Tok], pos: &mut usize) -> Option<String> {
    let save = *pos;
    skip_spaces(tokens, pos);
    if !matches!(tokens.get(*pos), Some(Tok::LBracket)) {
        *pos = save;
        return None;
    }
    *pos += 1;
    let mut inner = Vec::new();
    let mut depth = 1usize;
    while *pos < tokens.len() && depth > 0 {
        match &tokens[*pos] {
            Tok::LBracket => {
                depth += 1;
                inner.push(Tok::LBracket);
            }
            Tok::RBracket => {
                depth -= 1;
                if depth > 0 {
                    inner.push(Tok::RBracket);
                }
            }
            tok => inner.push(tok.clone()),
        }
        *pos += 1;
    }
    let mut sub = 0usize;
    Some(convert_seq(&inner, &mut sub, false, false))
}

fn convert_seq(
    tokens: &[Tok],
    pos: &mut usize,
    stop_on_rbrace: bool,
    stop_on_end: bool,
) -> String {
    let mut out = String::new();
    while *pos < tokens.len() {
        match &tokens[*pos] {
            Tok::RBrace if stop_on_rbrace => {
                *pos += 1;
                break;
            }
            Tok::Cmd(c) if stop_on_end && c == "end" => {
                break;
            }
            _ => {
                let piece = convert_one(tokens, pos);
                push_piece(&mut out, &piece);
            }
        }
    }
    out.trim().to_owned()
}

fn convert_one(tokens: &[Tok], pos: &mut usize) -> String {
    let Some(tok) = tokens.get(*pos).cloned() else {
        return String::new();
    };
    *pos += 1;

    match tok {
        Tok::Space => " ".to_owned(),
        Tok::Text(c) => c.to_string(),
        Tok::LBracket => "[".to_owned(),
        Tok::RBracket => "]".to_owned(),
        Tok::Amp => " & ".to_owned(),
        Tok::RowBreak => " \\ ".to_owned(),
        Tok::LBrace => {
            let inner = convert_seq(tokens, pos, true, false);
            format!("({inner})")
        }
        Tok::RBrace => String::new(),
        Tok::Sub => {
            let arg = read_script_arg(tokens, pos);
            format!("_{arg}")
        }
        Tok::Sup => {
            let arg = read_script_arg(tokens, pos);
            format!("^{arg}")
        }
        Tok::Cmd(cmd) => convert_command(&cmd, tokens, pos),
    }
}

fn read_script_arg(tokens: &[Tok], pos: &mut usize) -> String {
    skip_spaces(tokens, pos);
    match tokens.get(*pos) {
        Some(Tok::LBrace) => {
            *pos += 1;
            let inner = convert_seq(tokens, pos, true, false);
            format!("({inner})")
        }
        Some(_) => {
            let piece = convert_one(tokens, pos);
            let t = piece.trim();
            if t.chars().count() == 1 && t.chars().all(|c| c.is_ascii_alphanumeric()) {
                t.to_owned()
            } else {
                format!("({t})")
            }
        }
        None => String::new(),
    }
}

fn convert_command(cmd: &str, tokens: &[Tok], pos: &mut usize) -> String {
    match cmd {
        "frac" | "dfrac" | "tfrac" => {
            let num = read_arg_converted(tokens, pos);
            let den = read_arg_converted(tokens, pos);
            format!("({num})/({den})")
        }
        "sqrt" => {
            if let Some(root_n) = read_optional_bracket(tokens, pos) {
                let inner = read_arg_converted(tokens, pos);
                format!("root({root_n}, {inner})")
            } else {
                let inner = read_arg_converted(tokens, pos);
                format!("sqrt({inner})")
            }
        }
        "text" | "operatorname" | "mbox" => {
            let text = read_braced_raw(tokens, pos).replace('"', "\\\"");
            format!("\"{text}\"")
        }
        "mathrm" => format!("upright({})", read_arg_converted(tokens, pos)),
        "mathbf" | "bm" => format!("bold({})", read_arg_converted(tokens, pos)),
        "mathit" => format!("italic({})", read_arg_converted(tokens, pos)),
        "mathbb" => format!("bb({})", read_arg_converted(tokens, pos)),
        "mathcal" => format!("cal({})", read_arg_converted(tokens, pos)),
        "hat" => format!("hat({})", read_arg_converted(tokens, pos)),
        "bar" => format!("macron({})", read_arg_converted(tokens, pos)),
        "overline" => format!("overline({})", read_arg_converted(tokens, pos)),
        "underline" => format!("underline({})", read_arg_converted(tokens, pos)),
        "vec" => format!("arrow({})", read_arg_converted(tokens, pos)),
        "tilde" => format!("tilde({})", read_arg_converted(tokens, pos)),
        "dot" => format!("dot({})", read_arg_converted(tokens, pos)),
        "ddot" => format!("dot.double({})", read_arg_converted(tokens, pos)),
        "begin" => convert_env(tokens, pos),
        "end" => {
            let _ = read_braced_raw(tokens, pos);
            String::new()
        }
        "left" | "right" => {
            skip_spaces(tokens, pos);
            match tokens.get(*pos).cloned() {
                Some(Tok::Text('.')) => {
                    *pos += 1;
                    String::new()
                }
                Some(Tok::Text(c @ ('(' | ')' | '[' | ']' | '|'))) => {
                    *pos += 1;
                    c.to_string()
                }
                Some(Tok::Cmd(d)) if d == "{" || d == "}" || d == "|" => {
                    *pos += 1;
                    if d == "|" { "||".to_owned() } else { d }
                }
                Some(Tok::Cmd(d)) if d == "langle" => {
                    *pos += 1;
                    "chevron.l".to_owned()
                }
                Some(Tok::Cmd(d)) if d == "rangle" => {
                    *pos += 1;
                    "chevron.r".to_owned()
                }
                _ => String::new(),
            }
        }
        "{" => "{".to_owned(),
        "}" => "}".to_owned(),
        "|" => "||".to_owned(),
        "%" => "\\%".to_owned(),
        "$" => "\\$".to_owned(),
        "," => "thin".to_owned(),
        ":" | ";" => "med".to_owned(),
        "!" => String::new(),
        " " => " ".to_owned(),
        "quad" => "quad".to_owned(),
        "qquad" => "wide".to_owned(),
        other => map_symbol_or_func(other).to_owned(),
    }
}

fn convert_env(tokens: &[Tok], pos: &mut usize) -> String {
    let env_name = read_braced_raw(tokens, pos);
    let mut inner = Vec::new();
    let mut depth = 1usize;
    while *pos < tokens.len() && depth > 0 {
        match &tokens[*pos] {
            Tok::Cmd(c) if c == "begin" => {
                inner.push(Tok::Cmd(c.clone()));
                *pos += 1;
                depth += 1;
            }
            Tok::Cmd(c) if c == "end" => {
                depth -= 1;
                if depth == 0 {
                    *pos += 1;
                    let _ = read_braced_raw(tokens, pos);
                    break;
                }
                inner.push(Tok::Cmd(c.clone()));
                *pos += 1;
            }
            tok => {
                inner.push(tok.clone());
                *pos += 1;
            }
        }
    }

    let rows = split_env_rows(&inner);
    let converted_rows: Vec<Vec<String>> = rows
        .into_iter()
        .map(|row| {
            split_env_cells(&row)
                .into_iter()
                .map(|cell| {
                    let mut cpos = 0usize;
                    convert_seq(&cell, &mut cpos, false, false)
                })
                .collect()
        })
        .collect();

    match env_name.as_str() {
        "pmatrix" => format_matrix(Some("\""), Some("("), &converted_rows),
        "bmatrix" => format_matrix(Some("\""), Some("["), &converted_rows),
        "vmatrix" => format_matrix(Some("\""), Some("|"), &converted_rows),
        "Vmatrix" => format_matrix(Some("\""), Some("||"), &converted_rows),
        "matrix" => format_matrix(None, None, &converted_rows),
        "cases" => {
            let items: Vec<String> = converted_rows
                .into_iter()
                .filter(|r| !r.is_empty())
                .map(|r| {
                    if r.len() > 1 {
                        r.join(" & ")
                    } else {
                        r[0].clone()
                    }
                })
                .collect();
            format!("cases({})", items.join(", "))
        }
        "aligned" | "align" | "align*" | "gathered" => converted_rows
            .into_iter()
            .filter(|r| !r.is_empty())
            .map(|r| r.join(" & "))
            .collect::<Vec<_>>()
            .join(" \\ "),
        _ => converted_rows
            .into_iter()
            .map(|r| r.join(" "))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn format_matrix(_q: Option<&str>, delim: Option<&str>, rows: &[Vec<String>]) -> String {
    let row_strs: Vec<String> = rows
        .iter()
        .filter(|r| !(r.len() == 1 && r[0].is_empty()))
        .map(|r| r.join(", "))
        .collect();
    match delim {
        Some(d) => format!("mat(delim: \"{d}\", {})", row_strs.join("; ")),
        None => format!("mat(delim: #none, {})", row_strs.join("; ")),
    }
}

fn split_env_rows(tokens: &[Tok]) -> Vec<Vec<Tok>> {
    let mut rows = Vec::new();
    let mut cur = Vec::new();
    let mut depth = 0usize;
    for tok in tokens {
        match tok {
            Tok::LBrace => {
                depth += 1;
                cur.push(tok.clone());
            }
            Tok::RBrace => {
                depth = depth.saturating_sub(1);
                cur.push(tok.clone());
            }
            Tok::RowBreak if depth == 0 => {
                rows.push(std::mem::take(&mut cur));
            }
            _ => cur.push(tok.clone()),
        }
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows
}

fn split_env_cells(tokens: &[Tok]) -> Vec<Vec<Tok>> {
    let mut cells = Vec::new();
    let mut cur = Vec::new();
    let mut depth = 0usize;
    for tok in tokens {
        match tok {
            Tok::LBrace => {
                depth += 1;
                cur.push(tok.clone());
            }
            Tok::RBrace => {
                depth = depth.saturating_sub(1);
                cur.push(tok.clone());
            }
            Tok::Amp if depth == 0 => {
                cells.push(std::mem::take(&mut cur));
            }
            _ => cur.push(tok.clone()),
        }
    }
    cells.push(cur);
    cells
}

fn push_piece(out: &mut String, piece: &str) {
    if piece.is_empty() {
        return;
    }
    if piece == " " {
        if !out.ends_with(' ') && !out.is_empty() {
            out.push(' ');
        }
        return;
    }
    let needs_sep = match (out.chars().next_back(), piece.chars().next()) {
        (Some(a), Some(b)) => {
            (a.is_ascii_alphanumeric() || a == '.')
                && (b.is_ascii_alphanumeric() || b == '\\')
        }
        _ => false,
    };
    if needs_sep {
        out.push(' ');
    }
    out.push_str(piece);
}

fn clean_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_owned()
}

fn map_symbol_or_func(cmd: &str) -> &str {
    match cmd {
        // Greek lowercase
        "alpha" => "alpha",
        "beta" => "beta",
        "gamma" => "gamma",
        "delta" => "delta",
        "epsilon" => "epsilon",
        "varepsilon" => "epsilon.alt",
        "zeta" => "zeta",
        "eta" => "eta",
        "theta" => "theta",
        "vartheta" => "theta.alt",
        "iota" => "iota",
        "kappa" => "kappa",
        "lambda" => "lambda",
        "mu" => "mu",
        "nu" => "nu",
        "xi" => "xi",
        "pi" => "pi",
        "varpi" => "pi.alt",
        "rho" => "rho",
        "varrho" => "rho.alt",
        "sigma" => "sigma",
        "varsigma" => "sigma.alt",
        "tau" => "tau",
        "upsilon" => "upsilon",
        "phi" => "phi",
        "varphi" => "phi.alt",
        "chi" => "chi",
        "psi" => "psi",
        "omega" => "omega",
        // Greek uppercase
        "Gamma" => "Gamma",
        "Delta" => "Delta",
        "Theta" => "Theta",
        "Lambda" => "Lambda",
        "Xi" => "Xi",
        "Pi" => "Pi",
        "Sigma" => "Sigma",
        "Upsilon" => "Upsilon",
        "Phi" => "Phi",
        "Psi" => "Psi",
        "Omega" => "Omega",
        // Big operators
        "sum" => "sum",
        "prod" => "product",
        "coprod" => "product.co",
        "int" => "integral",
        "iint" => "integral.double",
        "iiint" => "integral.triple",
        "oint" => "integral.cont",
        "lim" => "lim",
        "limsup" => "limsup",
        "liminf" => "liminf",
        // Binary / relational / logic symbols
        "infty" => "infinity",
        "times" => "times",
        "cdot" => "dot.op",
        "pm" => "plus.minus",
        "mp" => "minus.plus",
        "div" => "div",
        "le" | "leq" => "<=",
        "ge" | "geq" => ">=",
        "ne" | "neq" => "!=",
        "approx" => "approx",
        "equiv" => "equiv",
        "sim" => "tilde.op",
        "simeq" => "tilde.eq",
        "cong" => "tilde.equiv",
        "propto" => "prop",
        "partial" => "diff",
        "nabla" => "nabla",
        "forall" => "forall",
        "exists" => "exists",
        "nexists" => "exists.not",
        "in" => "in",
        "notin" => "in.not",
        "ni" => "in.rev",
        "subset" => "subset",
        "subseteq" => "subset.eq",
        "supset" => "supset",
        "supseteq" => "supset.eq",
        "cup" => "union",
        "cap" => "inter",
        "setminus" => "without",
        "emptyset" | "varnothing" => "emptyset",
        "land" | "wedge" => "and",
        "lor" | "vee" => "or",
        "neg" | "lnot" => "not",
        "to" | "rightarrow" => "->",
        "leftarrow" => "<-",
        "leftrightarrow" => "<->",
        "Rightarrow" | "implies" => "==>",
        "Leftarrow" => "<==",
        "Leftrightarrow" | "iff" => "<==>",
        "mapsto" => "|->",
        "ldots" | "dots" => "dots.h",
        "cdots" => "dots.c",
        "vdots" => "dots.v",
        "ddots" => "dots.down",
        "langle" => "chevron.l",
        "rangle" => "chevron.r",
        "lfloor" => "floor.l",
        "rfloor" => "floor.r",
        "lceil" => "ceil.l",
        "rceil" => "ceil.r",
        "star" => "star",
        "circ" => "circle.small",
        "bullet" => "bullet",
        "prime" => "prime",
        "perp" => "perp",
        "parallel" => "parallel",
        // Standard functions
        "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "arcsin" | "arccos" | "arctan" | "sinh"
        | "cosh" | "tanh" | "coth" | "log" | "ln" | "lg" | "exp" | "min" | "max" | "sup" | "inf"
        | "det" | "gcd" | "arg" | "deg" | "dim" | "ker" | "Pr" => cmd,
        other => other,
    }
}
