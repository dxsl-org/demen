//! Pure-Rust vector SVG rendering and 300-DPI PNG rasterization for `.demen` documents.
pub mod chart;
pub mod diagram;
pub mod latex;
pub mod math;
pub mod plot;

use std::sync::{Arc, LazyLock};

use resvg::tiny_skia;
use resvg::usvg;

use crate::DocError;

static FONT_DB: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut db = usvg::fontdb::Database::new();
    db.load_system_fonts();
    Arc::new(db)
});

/// Palette and typography configuration for rendered SVG visuals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderTheme {
    pub bg: String,
    pub surface: String,
    pub text: String,
    pub muted: String,
    pub grid: String,
    pub axis: String,
    pub accent: String,
    pub series: Vec<String>,
    pub font_family: String,
}

impl RenderTheme {
    /// Warm-paper and ink-blue accessible light theme matching Demen design tokens.
    pub fn light() -> Self {
        Self {
            bg: "#FAF8F4".to_owned(),
            surface: "#FFFFFF".to_owned(),
            text: "#1F242D".to_owned(),
            muted: "#5A6475".to_owned(),
            grid: "#E2DFD7".to_owned(),
            axis: "#8892A2".to_owned(),
            accent: "#254E70".to_owned(),
            series: vec![
                "#254E70".to_owned(),
                "#D96B27".to_owned(),
                "#2E7D5B".to_owned(),
                "#8A4B9E".to_owned(),
                "#C0392B".to_owned(),
                "#1F8A9C".to_owned(),
            ],
            font_family: "Segoe UI, Noto Sans, Arial, sans-serif".to_owned(),
        }
    }

    /// Dark-slate theme for dark UI modes and presentations.
    pub fn dark() -> Self {
        Self {
            bg: "#181A1F".to_owned(),
            surface: "#22252D".to_owned(),
            text: "#EAECEF".to_owned(),
            muted: "#9BA3B0".to_owned(),
            grid: "#343944".to_owned(),
            axis: "#6F7785".to_owned(),
            accent: "#5FA8E6".to_owned(),
            series: vec![
                "#5FA8E6".to_owned(),
                "#F29252".to_owned(),
                "#4EC48E".to_owned(),
                "#BA7ED1".to_owned(),
                "#EB6B5E".to_owned(),
                "#4AC1D4".to_owned(),
            ],
            font_family: "Segoe UI, Noto Sans, Arial, sans-serif".to_owned(),
        }
    }

    /// Returns the series color for index `idx`, cycling smoothly across the palette.
    pub fn series_color(&self, idx: usize) -> &str {
        if self.series.is_empty() {
            &self.accent
        } else {
            &self.series[idx % self.series.len()]
        }
    }
}

impl Default for RenderTheme {
    fn default() -> Self {
        Self::light()
    }
}

/// Rendered vector SVG output paired with logical CSS pixel dimensions.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedVisual {
    pub svg: String,
    pub width: f32,
    pub height: f32,
}

/// Rasterizes an SVG string into a `tiny_skia::Pixmap` scaled by `scale` (`1.0` = 96 DPI).
fn render_svg_to_pixmap(svg: &str, scale: f32) -> Result<tiny_skia::Pixmap, DocError> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(DocError::Render(format!("invalid raster scale: {scale}")));
    }
    let opt = usvg::Options {
        fontdb: Arc::clone(&FONT_DB),
        ..usvg::Options::default()
    };
    let tree =
        usvg::Tree::from_str(svg, &opt).map_err(|e| DocError::Render(format!("svg parse: {e}")))?;
    let size = tree.size();
    let w = ((size.width() * scale).ceil() as u32).clamp(1, 8192);
    let h = ((size.height() * scale).ceil() as u32).clamp(1, 8192);
    let mut pixmap = tiny_skia::Pixmap::new(w, h)
        .ok_or_else(|| DocError::Render(format!("cannot allocate {w}x{h} pixmap")))?;
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Ok(pixmap)
}

/// Rasterizes an SVG string into PNG bytes scaled by `scale` (`1.0` = 96 DPI).
pub fn rasterize_svg_to_png(svg: &str, scale: f32) -> Result<Vec<u8>, DocError> {
    let pixmap = render_svg_to_pixmap(svg, scale)?;
    pixmap
        .encode_png()
        .map_err(|e| DocError::Render(format!("png encode: {e}")))
}

/// Rasterizes an SVG string into tightly packed straight-alpha BGRA bytes `(width, height, pixels)`
/// ready for `lipos::canvas::Bitmap::from_bgra`.
pub fn rasterize_svg_to_bgra(svg: &str, scale: f32) -> Result<(u32, u32, Vec<u8>), DocError> {
    let pixmap = render_svg_to_pixmap(svg, scale)?;
    let w = pixmap.width();
    let h = pixmap.height();
    let pixels_in = pixmap.pixels();
    let mut bgra = Vec::with_capacity(pixels_in.len() * 4);
    for px in pixels_in {
        let c = px.demultiply();
        bgra.push(c.blue());
        bgra.push(c.green());
        bgra.push(c.red());
        bgra.push(c.alpha());
    }
    Ok((w, h, bgra))
}

/// Rasterizes an SVG string into a 300-DPI PNG (`scale = 300 / 96`).
pub fn rasterize_svg_to_png_300dpi(svg: &str) -> Result<Vec<u8>, DocError> {
    rasterize_svg_to_png(svg, 300.0 / 96.0)
}

/// Encodes straight-alpha BGRA pixel rows into PNG bytes (for clipboard screenshots saved to `.demen` ZIP).
pub fn encode_bgra_to_png(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, DocError> {
    if width == 0 || height == 0 {
        return Err(DocError::Render("cannot encode 0x0 image".to_owned()));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| DocError::Render("image dimensions overflow".to_owned()))?;
    if bgra.len() != expected {
        return Err(DocError::Render(format!(
            "expected {expected} BGRA bytes for {width}x{height}, got {}",
            bgra.len()
        )));
    }

    let mut rgba_premul = Vec::with_capacity(expected);
    for px in bgra.as_chunks::<4>().0 {
        let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
        let color = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
        rgba_premul.push(color.red());
        rgba_premul.push(color.green());
        rgba_premul.push(color.blue());
        rgba_premul.push(color.alpha());
    }
    let size = tiny_skia::IntSize::from_wh(width, height)
        .ok_or_else(|| DocError::Render(format!("invalid PNG size {width}x{height}")))?;
    let pixmap = tiny_skia::Pixmap::from_vec(rgba_premul, size)
        .ok_or_else(|| DocError::Render("failed to construct Pixmap for PNG".to_owned()))?;
    pixmap
        .encode_png()
        .map_err(|e| DocError::Render(format!("png encode: {e}")))
}

/// Normalizes an embedded image asset (`PNG`, `JPEG`, `WebP`, `GIF`, or `SVG`) into
/// deterministic PNG bytes plus its pixel `(width, height)` for Office & PDF exporters.
pub fn normalize_asset_to_png(path: &str, bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), DocError> {
    let lower = path.to_ascii_lowercase();
    let trimmed_start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map(|i| &bytes[i..])
        .unwrap_or(bytes);
    let is_svg = lower.ends_with(".svg")
        || trimmed_start.starts_with(b"<svg")
        || trimmed_start.starts_with(b"<?xml");

    if is_svg {
        let svg = std::str::from_utf8(bytes)
            .map_err(|e| DocError::Render(format!("svg asset `{path}` invalid UTF-8: {e}")))?;
        let (w, h, bgra) = rasterize_svg_to_bgra(svg, 2.0)?;
        let png = encode_bgra_to_png(w, h, &bgra)?;
        return Ok((png, w, h));
    }

    let img = image::load_from_memory(bytes)
        .map_err(|e| DocError::Render(format!("image decode `{path}`: {e}")))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let raw = rgba.as_raw();
    let mut bgra = Vec::with_capacity(raw.len());
    for px in raw.as_chunks::<4>().0 {
        bgra.push(px[2]);
        bgra.push(px[1]);
        bgra.push(px[0]);
        bgra.push(px[3]);
    }
    let png = encode_bgra_to_png(w, h, &bgra)?;
    Ok((png, w, h))
}

/// Packs PNG frames `(side_px, png_bytes)` into a multi-resolution Windows `.ico` container.
pub fn encode_png_ico(frames: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let count = frames.len().min(u16::MAX as usize);
    let header_len = 6 + 16 * count;
    let total_payload: usize = frames.iter().take(count).map(|(_, b)| b.len()).sum();
    let mut out = Vec::with_capacity(header_len + total_payload);

    // ICONDIR: reserved(0), type(1=icon), count
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(count as u16).to_le_bytes());

    let mut offset = header_len as u32;
    for (side, png) in frames.iter().take(count) {
        let dim = if *side >= 256 { 0u8 } else { *side as u8 };
        out.push(dim); // bWidth
        out.push(dim); // bHeight
        out.push(0); // bColorCount
        out.push(0); // bReserved
        out.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
        out.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
        out.extend_from_slice(&(png.len() as u32).to_le_bytes()); // dwBytesInRes
        out.extend_from_slice(&offset.to_le_bytes()); // dwImageOffset
        offset = offset.saturating_add(png.len() as u32);
    }

    for (_, png) in frames.iter().take(count) {
        out.extend_from_slice(png);
    }
    out
}

/// Packs PNG chunks `(ostype, png_bytes)` into an Apple `.icns` container.
pub fn encode_png_icns(frames: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let total_len: usize = 8 + frames.iter().map(|(_, b)| 8 + b.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&(total_len as u32).to_be_bytes());
    for (ostype, png) in frames {
        out.extend_from_slice(ostype);
        out.extend_from_slice(&((8 + png.len()) as u32).to_be_bytes());
        out.extend_from_slice(png);
    }
    out
}

/// Truncates a string cleanly on character boundaries with an ellipsis when exceeding `max_chars`.
pub(crate) fn truncate_chars(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_owned()
    } else if max_chars > 1 {
        let mut out: String = chars[..max_chars - 1].iter().collect();
        out.push('…');
        out
    } else {
        "…".to_owned()
    }
}

/// Escapes text safely for XML/SVG elements and attributes.
pub(crate) fn xml_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Computes human-friendly axis tick positions spanning `[min, max]`.
pub(crate) fn nice_ticks(min: f64, max: f64, target_count: usize) -> Vec<f64> {
    let count = target_count.max(2);
    let (lo, hi) = if !min.is_finite() || !max.is_finite() {
        (0.0, 1.0)
    } else if (max - min).abs() < 1e-12 {
        let delta = if min.abs() < 1e-9 {
            1.0
        } else {
            min.abs() * 0.25
        };
        (min - delta, max + delta)
    } else if min > max {
        (max, min)
    } else {
        (min, max)
    };

    let range = nice_num(hi - lo, false);
    let step = nice_num(range / (count - 1) as f64, true);
    let graph_min = (lo / step).floor() * step;
    let graph_max = (hi / step).ceil() * step;

    let mut ticks = Vec::new();
    let mut v = graph_min;
    let limit = graph_max + 0.5 * step;
    while v <= limit && ticks.len() < 32 {
        let clean = if v.abs() < step * 1e-9 { 0.0 } else { v };
        ticks.push(clean);
        v += step;
    }
    ticks
}

fn nice_num(range: f64, round: bool) -> f64 {
    let exp = range.log10().floor();
    let frac = range / 10f64.powf(exp);
    let nice = if round {
        if frac < 1.5 {
            1.0
        } else if frac < 3.0 {
            2.0
        } else if frac < 7.0 {
            5.0
        } else {
            10.0
        }
    } else if frac <= 1.0 {
        1.0
    } else if frac <= 2.0 {
        2.0
    } else if frac <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * 10f64.powf(exp)
}

/// Formats axis tick values concisely, compacting large magnitudes (`K`, `M`, `B`).
pub(crate) fn fmt_tick(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let clean = if v.abs() < 1e-11 { 0.0 } else { v };
    let abs = clean.abs();
    if abs >= 1e9 {
        trim_float(clean / 1e9, 2) + "B"
    } else if abs >= 1e6 {
        trim_float(clean / 1e6, 2) + "M"
    } else if abs >= 1e4 {
        trim_float(clean / 1e3, 1) + "K"
    } else if (clean - clean.round()).abs() < 1e-8 {
        format!("{}", clean.round() as i64)
    } else {
        trim_float(clean, 2)
    }
}

fn trim_float(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub(crate) fn parse_svg_dimensions(svg: &str) -> (f32, f32) {
    let w = extract_attr_len(svg, "width");
    let h = extract_attr_len(svg, "height");
    if let (Some(w), Some(h)) = (w, h) {
        return (w.max(1.0), h.max(1.0));
    }
    if let Some(vb) = extract_attr_str(svg, "viewBox") {
        let nums: Vec<f32> = vb
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse::<f32>().ok())
            .collect();
        if nums.len() == 4 {
            return (nums[2].max(1.0), nums[3].max(1.0));
        }
    }
    (100.0, 40.0)
}

fn extract_attr_str<'a>(svg: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let pos = svg.find(&needle)?;
    let rest = &svg[pos + needle.len()..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn extract_attr_len(svg: &str, name: &str) -> Option<f32> {
    let raw = extract_attr_str(svg, name)?.trim();
    if let Some(pt) = raw.strip_suffix("pt") {
        pt.trim().parse::<f32>().ok().map(|v| v * (96.0 / 72.0))
    } else if let Some(px) = raw.strip_suffix("px") {
        px.trim().parse::<f32>().ok()
    } else {
        raw.parse::<f32>().ok()
    }
}
