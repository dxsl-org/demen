//! Pure-Rust 2D mathematical function plotter (`f(x) -> SVG`) with discontinuity splitting.
use std::f64::consts::{E, PI};
use std::fmt::Write;

use crate::DocError;
use crate::ast::PlotBlock;
use crate::render::{RenderTheme, RenderedVisual, fmt_tick, nice_ticks, xml_esc};

const SAMPLES: usize = 400;

/// Renders a [`PlotBlock`] into a Cartesian vector [`RenderedVisual`].
pub fn render_plot(plot: &PlotBlock, theme: &RenderTheme) -> Result<RenderedVisual, DocError> {
    if plot.expressions.is_empty() {
        return Err(DocError::Render(format!(
            "plot `{}` has no expressions",
            plot.id
        )));
    }

    let (x_min, x_max) = plot.domain.unwrap_or((-10.0, 10.0));
    if !x_min.is_finite() || !x_max.is_finite() || x_min >= x_max {
        return Err(DocError::Render(format!(
            "plot `{}` has invalid domain [{x_min}, {x_max}]",
            plot.id
        )));
    }

    let mut compiled = Vec::with_capacity(plot.expressions.len());
    for raw_expr in &plot.expressions {
        let rhs = strip_lhs_assignment(raw_expr);
        let ast = parse_math_expr(rhs)?;
        compiled.push((raw_expr.clone(), ast));
    }

    let mut curves: Vec<(&str, Vec<(f64, f64)>)> = Vec::with_capacity(compiled.len());
    let mut finite_ys = Vec::new();
    for (label, ast) in &compiled {
        let mut pts = Vec::with_capacity(SAMPLES + 1);
        for i in 0..=SAMPLES {
            let t = i as f64 / SAMPLES as f64;
            let x = x_min + t * (x_max - x_min);
            let y = eval_expr(ast, x);
            if y.is_finite() {
                finite_ys.push(y);
            }
            pts.push((x, y));
        }
        curves.push((label.as_str(), pts));
    }

    if finite_ys.is_empty() {
        return Err(DocError::Render(format!(
            "plot `{}` produced no finite points on [{x_min}, {x_max}]",
            plot.id
        )));
    }

    let (raw_y_min, raw_y_max) = match plot
        .options
        .get("yrange")
        .and_then(|s| parse_pair(s))
    {
        Some((lo, hi)) if lo.is_finite() && hi.is_finite() && lo < hi => (lo, hi),
        _ => robust_y_bounds(&mut finite_ys),
    };

    let width = plot
        .options
        .get("width")
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(680.0)
        .clamp(280.0, 1800.0);
    let height = plot
        .options
        .get("height")
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(400.0)
        .clamp(220.0, 1200.0);

    let left = 60.0f64;
    let right = width as f64 - 24.0;
    let top = if plot.title.is_some() { 50.0 } else { 24.0 };
    let bottom = height as f64 - 56.0;
    let plot_w = (right - left).max(40.0);
    let plot_h = (bottom - top).max(40.0);

    let x_ticks = nice_ticks(x_min, x_max, 6);
    let y_ticks = nice_ticks(raw_y_min, raw_y_max, 5);
    let y_min = *y_ticks.first().unwrap_or(&raw_y_min);
    let y_max = *y_ticks.last().unwrap_or(&raw_y_max);
    let y_span = (y_max - y_min).max(1e-9);
    let x_span = (x_max - x_min).max(1e-9);

    let x_px = |x: f64| left + ((x - x_min) / x_span) * plot_w;
    let y_px = |y: f64| bottom - ((y - y_min) / y_span) * plot_h;

    let mut svg = String::with_capacity(4096);
    let clip_id = format!("plot-clip-{}", sanitize_id(&plot.id));
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" font-family=\"{}\">",
        xml_esc(&theme.font_family)
    );
    let _ = writeln!(
        svg,
        "  <defs><clipPath id=\"{clip_id}\"><rect x=\"{left:.1}\" y=\"{top:.1}\" width=\"{plot_w:.1}\" height=\"{plot_h:.1}\"/></clipPath></defs>"
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" rx=\"8\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"/>",
        xml_esc(&theme.surface),
        xml_esc(&theme.grid)
    );

    if let Some(title) = &plot.title {
        let _ = writeln!(
            svg,
            "  <text x=\"{}\" y=\"30\" text-anchor=\"middle\" font-size=\"15\" font-weight=\"600\" fill=\"{}\">{}</text>",
            width * 0.5,
            xml_esc(&theme.text),
            xml_esc(title)
        );
    }

    for &t in &x_ticks {
        if t < x_min - 1e-9 || t > x_max + 1e-9 {
            continue;
        }
        let px = x_px(t);
        let _ = writeln!(
            svg,
            "  <line x1=\"{px:.1}\" y1=\"{top:.1}\" x2=\"{px:.1}\" y2=\"{bottom:.1}\" stroke=\"{}\" stroke-width=\"1\"/>",
            xml_esc(&theme.grid)
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{px:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\" fill=\"{}\">{}</text>",
            bottom + 16.0,
            xml_esc(&theme.muted),
            xml_esc(&fmt_tick(t))
        );
    }

    for &t in &y_ticks {
        let py = y_px(t);
        let _ = writeln!(
            svg,
            "  <line x1=\"{left:.1}\" y1=\"{py:.1}\" x2=\"{right:.1}\" y2=\"{py:.1}\" stroke=\"{}\" stroke-width=\"1\"/>",
            xml_esc(&theme.grid)
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"11\" fill=\"{}\">{}</text>",
            left - 8.0,
            py + 4.0,
            xml_esc(&theme.muted),
            xml_esc(&fmt_tick(t))
        );
    }

    if x_min <= 0.0 && x_max >= 0.0 {
        let zx = x_px(0.0);
        let _ = writeln!(
            svg,
            "  <line x1=\"{zx:.1}\" y1=\"{top:.1}\" x2=\"{zx:.1}\" y2=\"{bottom:.1}\" stroke=\"{}\" stroke-width=\"1.3\"/>",
            xml_esc(&theme.axis)
        );
    }
    if y_min <= 0.0 && y_max >= 0.0 {
        let zy = y_px(0.0);
        let _ = writeln!(
            svg,
            "  <line x1=\"{left:.1}\" y1=\"{zy:.1}\" x2=\"{right:.1}\" y2=\"{zy:.1}\" stroke=\"{}\" stroke-width=\"1.3\"/>",
            xml_esc(&theme.axis)
        );
    }

    let _ = writeln!(svg, "  <g clip-path=\"url(#{clip_id})\">");
    for (idx, (_, pts)) in curves.iter().enumerate() {
        let d = build_disjoint_path(pts, y_min, y_max, y_span, &x_px, &y_px);
        if !d.is_empty() {
            let color = xml_esc(theme.series_color(idx));
            let _ = writeln!(
                svg,
                "    <path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2.2\" stroke-linejoin=\"round\"/>"
            );
        }
    }
    svg.push_str("  </g>\n");

    let leg_step = 180.0;
    let total_w = (curves.len() as f64) * leg_step;
    let mut lx = ((width as f64 - total_w) * 0.5).max(20.0);
    let ly = height as f64 - 16.0;
    for (idx, (label, _)) in curves.iter().enumerate() {
        if lx + 40.0 > width as f64 {
            break;
        }
        let color = xml_esc(theme.series_color(idx));
        let _ = writeln!(
            svg,
            "  <line x1=\"{lx:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{color}\" stroke-width=\"2.5\"/>",
            ly - 4.0,
            lx + 16.0,
            ly - 4.0
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{ly:.1}\" font-size=\"11\" fill=\"{}\">{}</text>",
            lx + 22.0,
            xml_esc(&theme.text),
            xml_esc(label)
        );
        lx += leg_step;
    }

    svg.push_str("</svg>\n");
    Ok(RenderedVisual { svg, width, height })
}

fn build_disjoint_path(
    pts: &[(f64, f64)],
    y_min: f64,
    y_max: f64,
    y_span: f64,
    x_px: &dyn Fn(f64) -> f64,
    y_px: &dyn Fn(f64) -> f64,
) -> String {
    let lo_guard = y_min - 0.5 * y_span;
    let hi_guard = y_max + 0.5 * y_span;
    let mut d = String::new();
    let mut prev: Option<(f64, f64)> = None;

    for &(x, y) in pts {
        if !y.is_finite() || y < lo_guard || y > hi_guard {
            prev = None;
            continue;
        }
        let px = x_px(x);
        let py = y_px(y);
        if let Some((_, py_prev)) = prev {
            let jump = (y - py_prev).abs();
            let sign_flip = (y * py_prev) < 0.0;
            if jump > 0.55 * y_span && (sign_flip || jump > 1.2 * y_span) {
                let _ = write!(d, "M {px:.2} {py:.2} ");
            } else {
                let _ = write!(d, "L {px:.2} {py:.2} ");
            }
        } else {
            let _ = write!(d, "M {px:.2} {py:.2} ");
        }
        prev = Some((x, y));
    }
    d.trim_end().to_owned()
}

fn robust_y_bounds(ys: &mut [f64]) -> (f64, f64) {
    ys.sort_by(|a, b| a.total_cmp(b));
    let min = ys[0];
    let max = *ys.last().unwrap_or(&min);
    if ys.len() < 20 {
        return (min, max);
    }
    let p5 = ys[ys.len() * 5 / 100];
    let p95 = ys[ys.len() * 95 / 100];
    let core_span = (p95 - p5).abs();
    let full_span = (max - min).abs();
    if core_span > 1e-6 && full_span > 6.0 * core_span {
        let pad = 0.75 * core_span;
        (p5 - pad, p95 + pad)
    } else {
        (min, max)
    }
}

fn strip_lhs_assignment(raw: &str) -> &str {
    if let Some((lhs, rhs)) = raw.split_once('=') {
        let l = lhs.trim();
        if l.contains('(') || l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return rhs.trim();
        }
    }
    raw.trim()
}

fn parse_pair(raw: &str) -> Option<(f64, f64)> {
    let inner = raw.trim().trim_start_matches('[').trim_end_matches(']');
    let (a, b) = inner.split_once(',')?;
    Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?))
}

fn sanitize_id(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

#[derive(Debug, Clone)]
enum MathExpr {
    Num(f64),
    VarX,
    Neg(Box<MathExpr>),
    Bin(char, Box<MathExpr>, Box<MathExpr>),
    Call(String, Vec<MathExpr>),
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Op(char),
    LParen,
    RParen,
    Comma,
}

fn parse_math_expr(input: &str) -> Result<MathExpr, DocError> {
    let tokens = tokenize(input)?;
    let mut p = Parser {
        tokens: &tokens,
        pos: 0,
    };
    let expr = p.parse_add()?;
    if p.pos < tokens.len() {
        return Err(DocError::Render(format!(
            "unexpected trailing plot syntax in `{input}`"
        )));
    }
    Ok(expr)
}

fn tokenize(input: &str) -> Result<Vec<Tok>, DocError> {
    let bytes = input.as_bytes();
    let mut raw = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match b {
            b'(' => {
                raw.push(Tok::LParen);
                i += 1;
            }
            b')' => {
                raw.push(Tok::RParen);
                i += 1;
            }
            b',' => {
                raw.push(Tok::Comma);
                i += 1;
            }
            b'+' | b'-' | b'*' | b'/' | b'^' => {
                raw.push(Tok::Op(b as char));
                i += 1;
            }
            b'0'..=b'9' | b'.' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                let n = input[start..i].parse::<f64>().map_err(|_| {
                    DocError::Render(format!("invalid number `{}` in plot", &input[start..i]))
                })?;
                raw.push(Tok::Num(n));
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                raw.push(Tok::Ident(input[start..i].to_owned()));
            }
            other => {
                return Err(DocError::Render(format!(
                    "unexpected character `{}` in plot expression",
                    other as char
                )));
            }
        }
    }

    // Insert implicit multiplication (`2x`, `2(x+1)`, `)x`, `)(`, `x(` when `x` is not a function).
    let mut out = Vec::with_capacity(raw.len());
    for tok in raw {
        if let Some(prev) = out.last() {
            let needs_mul = match (prev, &tok) {
                (Tok::Num(_) | Tok::RParen, Tok::Ident(_) | Tok::LParen | Tok::Num(_)) => true,
                (Tok::Ident(name), Tok::LParen) if !is_builtin_fn(name) => true,
                (Tok::Ident(_), Tok::Num(_)) => true,
                _ => false,
            };
            if needs_mul {
                out.push(Tok::Op('*'));
            }
        }
        out.push(tok);
    }
    Ok(out)
}

fn is_builtin_fn(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "sinh"
            | "cosh"
            | "tanh"
            | "exp"
            | "ln"
            | "log"
            | "log10"
            | "sqrt"
            | "abs"
            | "floor"
            | "ceil"
            | "sign"
            | "min"
            | "max"
    )
}

struct Parser<'a> {
    tokens: &'a [Tok],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<Tok> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_add(&mut self) -> Result<MathExpr, DocError> {
        let mut lhs = self.parse_mul()?;
        while let Some(Tok::Op(op @ ('+' | '-'))) = self.peek() {
            let op = *op;
            self.pos += 1;
            let rhs = self.parse_mul()?;
            lhs = MathExpr::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<MathExpr, DocError> {
        let mut lhs = self.parse_unary()?;
        while let Some(Tok::Op(op @ ('*' | '/'))) = self.peek() {
            let op = *op;
            self.pos += 1;
            let rhs = self.parse_unary()?;
            lhs = MathExpr::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<MathExpr, DocError> {
        match self.peek() {
            Some(Tok::Op('+')) => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(Tok::Op('-')) => {
                self.pos += 1;
                Ok(MathExpr::Neg(Box::new(self.parse_unary()?)))
            }
            _ => self.parse_pow(),
        }
    }

    fn parse_pow(&mut self) -> Result<MathExpr, DocError> {
        let lhs = self.parse_primary()?;
        if matches!(self.peek(), Some(Tok::Op('^'))) {
            self.pos += 1;
            let rhs = self.parse_unary()?;
            return Ok(MathExpr::Bin('^', Box::new(lhs), Box::new(rhs)));
        }
        Ok(lhs)
    }

    fn parse_primary(&mut self) -> Result<MathExpr, DocError> {
        match self.bump() {
            Some(Tok::Num(n)) => Ok(MathExpr::Num(n)),
            Some(Tok::LParen) => {
                let inner = self.parse_add()?;
                if !matches!(self.bump(), Some(Tok::RParen)) {
                    return Err(DocError::Render("missing `)` in plot expression".into()));
                }
                Ok(inner)
            }
            Some(Tok::Ident(name)) => {
                if matches!(self.peek(), Some(Tok::LParen)) {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Tok::RParen)) {
                        loop {
                            args.push(self.parse_add()?);
                            match self.peek() {
                                Some(Tok::Comma) => self.pos += 1,
                                Some(Tok::RParen) => break,
                                _ => {
                                    return Err(DocError::Render(
                                        "expected `,` or `)` in plot call".into(),
                                    ));
                                }
                            }
                        }
                    }
                    self.pos += 1;
                    return Ok(MathExpr::Call(name, args));
                }
                match name.to_ascii_lowercase().as_str() {
                    "x" => Ok(MathExpr::VarX),
                    "pi" => Ok(MathExpr::Num(PI)),
                    "e" => Ok(MathExpr::Num(E)),
                    _ => Err(DocError::Render(format!("unknown symbol `{name}` in plot"))),
                }
            }
            other => Err(DocError::Render(format!(
                "unexpected token `{other:?}` in plot expression"
            ))),
        }
    }
}

fn eval_expr(expr: &MathExpr, x: f64) -> f64 {
    match expr {
        MathExpr::Num(n) => *n,
        MathExpr::VarX => x,
        MathExpr::Neg(inner) => -eval_expr(inner, x),
        MathExpr::Bin(op, a, b) => {
            let l = eval_expr(a, x);
            let r = eval_expr(b, x);
            match op {
                '+' => l + r,
                '-' => l - r,
                '*' => l * r,
                '/' => {
                    if r.abs() < 1e-12 {
                        f64::NAN
                    } else {
                        l / r
                    }
                }
                '^' => l.powf(r),
                _ => f64::NAN,
            }
        }
        MathExpr::Call(name, args) => {
            let vals: Vec<f64> = args.iter().map(|a| eval_expr(a, x)).collect();
            let v0 = vals.first().copied().unwrap_or(f64::NAN);
            match name.to_ascii_lowercase().as_str() {
                "sin" => v0.sin(),
                "cos" => v0.cos(),
                "tan" => v0.tan(),
                "asin" => v0.asin(),
                "acos" => v0.acos(),
                "atan" => v0.atan(),
                "sinh" => v0.sinh(),
                "cosh" => v0.cosh(),
                "tanh" => v0.tanh(),
                "exp" => v0.exp(),
                "ln" => v0.ln(),
                "log" | "log10" => v0.log10(),
                "sqrt" => v0.sqrt(),
                "abs" => v0.abs(),
                "floor" => v0.floor(),
                "ceil" => v0.ceil(),
                "sign" => {
                    if v0 > 0.0 {
                        1.0
                    } else if v0 < 0.0 {
                        -1.0
                    } else {
                        0.0
                    }
                }
                "min" => vals.into_iter().fold(f64::INFINITY, f64::min),
                "max" => vals.into_iter().fold(f64::NEG_INFINITY, f64::max),
                _ => f64::NAN,
            }
        }
    }
}
