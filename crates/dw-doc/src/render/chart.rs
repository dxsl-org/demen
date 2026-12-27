//! SVG data chart renderer bound directly to evaluated `.demen` sheets.
use std::f64::consts::PI;
use std::fmt::Write;

use crate::DocError;
use crate::ast::ChartBlock;
use crate::calc::{CellVal, EvaluatedCell, EvaluatedDocument, EvaluatedSheet, parse_cell_coord};
use crate::render::{
    RenderTheme, RenderedVisual, fmt_tick, nice_ticks, truncate_chars as truncate_label, xml_esc,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChartKind {
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Donut,
    Scatter,
    Combo,
}

impl ChartKind {
    fn parse(raw: &str) -> Result<Self, DocError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "column" | "col" => Ok(Self::Column),
            "bar" => Ok(Self::Bar),
            "line" => Ok(Self::Line),
            "area" => Ok(Self::Area),
            "pie" => Ok(Self::Pie),
            "donut" | "doughnut" => Ok(Self::Donut),
            "scatter" => Ok(Self::Scatter),
            "combo" => Ok(Self::Combo),
            other => Err(DocError::Render(format!(
                "unsupported chart type `{other}`"
            ))),
        }
    }
}

struct ChartSeries {
    name: String,
    values: Vec<Option<f64>>,
}

struct PreparedData {
    categories: Vec<String>,
    numeric_x: Vec<Option<f64>>,
    series: Vec<ChartSeries>,
}

/// Renders a [`ChartBlock`] using evaluated cell values from `eval`.
pub fn render_chart(
    chart: &ChartBlock,
    eval: &EvaluatedDocument,
    theme: &RenderTheme,
) -> Result<RenderedVisual, DocError> {
    let kind = ChartKind::parse(&chart.chart_type)?;
    let source_id = chart
        .source
        .as_deref()
        .ok_or_else(|| DocError::Render(format!("chart `{}` missing `source`", chart.id)))?;
    let sheet = eval.sheet(source_id).ok_or_else(|| {
        DocError::Render(format!(
            "chart `{}` references missing sheet `{source_id}`",
            chart.id
        ))
    })?;

    let data = prepare_data(chart, sheet)?;
    if data.categories.is_empty() || data.series.is_empty() {
        return Err(DocError::Render(format!(
            "chart `{}` has no plottable data rows or Y series",
            chart.id
        )));
    }

    let width = chart
        .options
        .get("width")
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(680.0)
        .clamp(280.0, 1800.0);
    let height = chart
        .options
        .get("height")
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(400.0)
        .clamp(220.0, 1200.0);

    let mut svg = String::with_capacity(4096);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" font-family=\"{}\">",
        xml_esc(&theme.font_family)
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" rx=\"8\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"/>",
        xml_esc(&theme.surface),
        xml_esc(&theme.grid)
    );

    let top_pad = if let Some(title) = &chart.title {
        let _ = writeln!(
            svg,
            "  <text x=\"{}\" y=\"30\" text-anchor=\"middle\" font-size=\"15\" font-weight=\"600\" fill=\"{}\">{}</text>",
            width * 0.5,
            xml_esc(&theme.text),
            xml_esc(title)
        );
        52.0f64
    } else {
        26.0f64
    };

    match kind {
        ChartKind::Pie | ChartKind::Donut => {
            draw_pie(
                &mut svg,
                &data,
                kind == ChartKind::Donut,
                width as f64,
                height as f64,
                top_pad,
                theme,
            )?;
        }
        ChartKind::Bar => {
            draw_horizontal_bar(&mut svg, &data, width as f64, height as f64, top_pad, theme);
        }
        ChartKind::Scatter => {
            draw_scatter(&mut svg, &data, width as f64, height as f64, top_pad, theme)?;
        }
        ChartKind::Column | ChartKind::Line | ChartKind::Area | ChartKind::Combo => {
            draw_cartesian(
                &mut svg,
                kind,
                &data,
                width as f64,
                height as f64,
                top_pad,
                theme,
            );
        }
    }

    svg.push_str("</svg>\n");
    Ok(RenderedVisual { svg, width, height })
}

fn prepare_data(chart: &ChartBlock, sheet: &EvaluatedSheet) -> Result<PreparedData, DocError> {
    let col_count = sheet
        .headers
        .len()
        .max(sheet.rows.iter().map(Vec::len).max().unwrap_or(0));
    if col_count < 2 {
        return Err(DocError::Render(format!(
            "sheet `{}` needs at least 2 columns for charting",
            sheet.id
        )));
    }

    let x_col = match &chart.x {
        Some(spec) => find_column(sheet, spec).ok_or_else(|| {
            DocError::Render(format!(
                "chart `{}` X column `{spec}` not found in sheet `{}`",
                chart.id, sheet.id
            ))
        })?,
        None => 0,
    };

    let y_cols: Vec<usize> = if chart.y.is_empty() {
        (0..col_count)
            .filter(|&c| {
                c != x_col
                    && sheet.rows.iter().any(|r| {
                        matches!(r.get(c).map(|cell| &cell.value), Some(CellVal::Number(_)))
                    })
            })
            .collect()
    } else {
        let mut cols = Vec::with_capacity(chart.y.len());
        for spec in &chart.y {
            let idx = find_column(sheet, spec).ok_or_else(|| {
                DocError::Render(format!(
                    "chart `{}` Y column `{spec}` not found in sheet `{}`",
                    chart.id, sheet.id
                ))
            })?;
            cols.push(idx);
        }
        cols
    };

    let exclude_last = chart
        .options
        .get("exclude_last")
        .is_some_and(|v| v.eq_ignore_ascii_case("true"));
    let row_slice = if exclude_last && sheet.rows.len() > 1 {
        &sheet.rows[..sheet.rows.len() - 1]
    } else {
        &sheet.rows[..]
    };

    let mut categories = Vec::with_capacity(row_slice.len());
    let mut numeric_x = Vec::with_capacity(row_slice.len());
    for (idx, row) in row_slice.iter().enumerate() {
        let label = row
            .get(x_col)
            .map(cell_display)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{}", idx + 1));
        categories.push(label);
        let nx = row.get(x_col).and_then(cell_number).or(Some(idx as f64));
        numeric_x.push(nx);
    }

    let mut series = Vec::with_capacity(y_cols.len());
    for &c in &y_cols {
        let name = sheet
            .headers
            .get(c)
            .map(|h| h.raw.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Series {}", c + 1));
        let values = row_slice
            .iter()
            .map(|r| r.get(c).and_then(cell_number))
            .collect();
        series.push(ChartSeries { name, values });
    }

    Ok(PreparedData {
        categories,
        numeric_x,
        series,
    })
}

fn find_column(sheet: &EvaluatedSheet, spec: &str) -> Option<usize> {
    let trimmed = spec.trim();
    if let Some((idx, _)) = sheet
        .headers
        .iter()
        .enumerate()
        .find(|(_, h)| h.raw.trim().eq_ignore_ascii_case(trimmed))
    {
        return Some(idx);
    }
    if let Some((_, col)) = parse_cell_coord(&format!("{trimmed}1")) {
        return Some(col);
    }
    None
}

fn cell_display(cell: &EvaluatedCell) -> String {
    if !cell.formatted.is_empty() {
        cell.formatted.clone()
    } else {
        cell.raw.trim().to_owned()
    }
}

fn cell_number(cell: &EvaluatedCell) -> Option<f64> {
    match cell.value {
        CellVal::Number(n) if n.is_finite() => Some(n),
        _ => None,
    }
}

fn data_min_max(series: &[ChartSeries]) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for s in series {
        for v in s.values.iter().flatten() {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        (0.0, 1.0)
    } else {
        (lo.min(0.0), hi.max(0.0))
    }
}

fn draw_cartesian(
    svg: &mut String,
    kind: ChartKind,
    data: &PreparedData,
    w: f64,
    h: f64,
    top: f64,
    theme: &RenderTheme,
) {
    let left = 68.0;
    let right = w - 24.0;
    let legend_h = if data.series.len() > 1 { 26.0 } else { 0.0 };
    let bottom = h - 42.0 - legend_h;
    let plot_w = (right - left).max(40.0);
    let plot_h = (bottom - top).max(40.0);

    let (dmin, dmax) = data_min_max(&data.series);
    let ticks = nice_ticks(dmin, dmax, 5);
    let y_min = *ticks.first().unwrap_or(&0.0);
    let y_max = *ticks.last().unwrap_or(&1.0);
    let y_span = (y_max - y_min).max(1e-9);
    let y_px = |v: f64| bottom - ((v - y_min) / y_span) * plot_h;

    for &t in &ticks {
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

    let zero_y = y_px(0.0).clamp(top, bottom);
    let _ = writeln!(
        svg,
        "  <line x1=\"{left:.1}\" y1=\"{top:.1}\" x2=\"{left:.1}\" y2=\"{bottom:.1}\" stroke=\"{}\" stroke-width=\"1.2\"/>",
        xml_esc(&theme.axis)
    );
    let _ = writeln!(
        svg,
        "  <line x1=\"{left:.1}\" y1=\"{zero_y:.1}\" x2=\"{right:.1}\" y2=\"{zero_y:.1}\" stroke=\"{}\" stroke-width=\"1.2\"/>",
        xml_esc(&theme.axis)
    );

    let n_cat = data.categories.len().max(1);
    let band_w = plot_w / n_cat as f64;
    for (ci, cat) in data.categories.iter().enumerate() {
        let cx = left + (ci as f64 + 0.5) * band_w;
        let label = truncate_label(cat, if n_cat > 8 { 10 } else { 18 });
        let _ = writeln!(
            svg,
            "  <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\" fill=\"{}\">{}</text>",
            bottom + 18.0,
            xml_esc(&theme.muted),
            xml_esc(&label)
        );
    }

    let n_ser = data.series.len();
    let bar_series_count = match kind {
        ChartKind::Column => n_ser,
        ChartKind::Combo => 1,
        _ => 0,
    };

    if bar_series_count > 0 {
        let group_w = band_w * 0.72;
        let single_w = (group_w / bar_series_count as f64).max(3.0);
        for (si, ser) in data.series.iter().take(bar_series_count).enumerate() {
            let color = xml_esc(theme.series_color(si));
            for (ci, val_opt) in ser.values.iter().enumerate() {
                let Some(val) = val_opt else { continue };
                let x = left + ci as f64 * band_w + (band_w - group_w) * 0.5 + si as f64 * single_w;
                let vy = y_px(*val);
                let (rect_y, rect_h) = if *val >= 0.0 {
                    (vy, (zero_y - vy).max(1.0))
                } else {
                    (zero_y, (vy - zero_y).max(1.0))
                };
                let _ = writeln!(
                    svg,
                    "  <rect x=\"{x:.1}\" y=\"{rect_y:.1}\" width=\"{:.1}\" height=\"{rect_h:.1}\" rx=\"2\" fill=\"{color}\"/>",
                    (single_w - 2.0).max(2.0)
                );
            }
        }
    }

    let line_start = match kind {
        ChartKind::Line | ChartKind::Area => 0,
        ChartKind::Combo => 1,
        ChartKind::Column => n_ser,
        _ => n_ser,
    };
    for (si, ser) in data.series.iter().enumerate().skip(line_start) {
        let color = xml_esc(theme.series_color(si));
        let mut pts = Vec::new();
        for (ci, val_opt) in ser.values.iter().enumerate() {
            if let Some(val) = val_opt {
                let cx = left + (ci as f64 + 0.5) * band_w;
                let cy = y_px(*val);
                pts.push((cx, cy));
            }
        }
        if pts.is_empty() {
            continue;
        }
        if kind == ChartKind::Area && pts.len() >= 2 {
            let mut poly = String::new();
            let _ = write!(poly, "{:.1},{:.1}", pts[0].0, zero_y);
            for (x, y) in &pts {
                let _ = write!(poly, " {x:.1},{y:.1}");
            }
            let _ = write!(poly, " {:.1},{zero_y:.1}", pts.last().unwrap().0);
            let _ = writeln!(
                svg,
                "  <polygon points=\"{poly}\" fill=\"{color}\" fill-opacity=\"0.20\"/>"
            );
        }
        if pts.len() >= 2 {
            let pt_str = pts
                .iter()
                .map(|(x, y)| format!("{x:.1},{y:.1}"))
                .collect::<Vec<_>>()
                .join(" ");
            let _ = writeln!(
                svg,
                "  <polyline fill=\"none\" stroke=\"{color}\" stroke-width=\"2.4\" points=\"{pt_str}\"/>"
            );
        }
        for (x, y) in pts {
            let _ = writeln!(
                svg,
                "  <circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"3.8\" fill=\"{color}\" stroke=\"{}\" stroke-width=\"1.2\"/>",
                xml_esc(&theme.surface)
            );
        }
    }

    if data.series.len() > 1 {
        draw_bottom_legend(svg, &data.series, w, h - 18.0, theme);
    }
}

fn draw_horizontal_bar(
    svg: &mut String,
    data: &PreparedData,
    w: f64,
    h: f64,
    top: f64,
    theme: &RenderTheme,
) {
    let left = 112.0;
    let right = w - 28.0;
    let legend_h = if data.series.len() > 1 { 26.0 } else { 0.0 };
    let bottom = h - 36.0 - legend_h;
    let plot_w = (right - left).max(40.0);
    let plot_h = (bottom - top).max(40.0);

    let (dmin, dmax) = data_min_max(&data.series);
    let ticks = nice_ticks(dmin, dmax, 5);
    let x_min = *ticks.first().unwrap_or(&0.0);
    let x_max = *ticks.last().unwrap_or(&1.0);
    let x_span = (x_max - x_min).max(1e-9);
    let x_px = |v: f64| left + ((v - x_min) / x_span) * plot_w;

    for &t in &ticks {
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

    let zero_x = x_px(0.0).clamp(left, right);
    let _ = writeln!(
        svg,
        "  <line x1=\"{zero_x:.1}\" y1=\"{top:.1}\" x2=\"{zero_x:.1}\" y2=\"{bottom:.1}\" stroke=\"{}\" stroke-width=\"1.2\"/>",
        xml_esc(&theme.axis)
    );

    let n_cat = data.categories.len().max(1);
    let n_ser = data.series.len().max(1);
    let band_h = plot_h / n_cat as f64;
    let group_h = band_h * 0.72;
    let single_h = (group_h / n_ser as f64).max(3.0);

    for (ci, cat) in data.categories.iter().enumerate() {
        let cy = top + (ci as f64 + 0.5) * band_h;
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"11\" fill=\"{}\">{}</text>",
            left - 8.0,
            cy + 4.0,
            xml_esc(&theme.text),
            xml_esc(&truncate_label(cat, 14))
        );
    }

    for (si, ser) in data.series.iter().enumerate() {
        let color = xml_esc(theme.series_color(si));
        for (ci, val_opt) in ser.values.iter().enumerate() {
            let Some(val) = val_opt else { continue };
            let y = top + ci as f64 * band_h + (band_h - group_h) * 0.5 + si as f64 * single_h;
            let vx = x_px(*val);
            let (rx, rw) = if *val >= 0.0 {
                (zero_x, (vx - zero_x).max(1.0))
            } else {
                (vx, (zero_x - vx).max(1.0))
            };
            let _ = writeln!(
                svg,
                "  <rect x=\"{rx:.1}\" y=\"{y:.1}\" width=\"{rw:.1}\" height=\"{:.1}\" rx=\"2\" fill=\"{color}\"/>",
                (single_h - 2.0).max(2.0)
            );
        }
    }

    if data.series.len() > 1 {
        draw_bottom_legend(svg, &data.series, w, h - 14.0, theme);
    }
}

fn draw_scatter(
    svg: &mut String,
    data: &PreparedData,
    w: f64,
    h: f64,
    top: f64,
    theme: &RenderTheme,
) -> Result<(), DocError> {
    let mut x_lo = f64::INFINITY;
    let mut x_hi = f64::NEG_INFINITY;
    for x in data.numeric_x.iter().flatten() {
        x_lo = x_lo.min(*x);
        x_hi = x_hi.max(*x);
    }
    if !x_lo.is_finite() {
        return Err(DocError::Render(
            "scatter chart has no finite X values".into(),
        ));
    }
    let (y_lo, y_hi) = data_min_max(&data.series);
    let x_ticks = nice_ticks(x_lo, x_hi, 5);
    let y_ticks = nice_ticks(y_lo, y_hi, 5);
    let x_min = *x_ticks.first().unwrap_or(&0.0);
    let x_max = *x_ticks.last().unwrap_or(&1.0);
    let y_min = *y_ticks.first().unwrap_or(&0.0);
    let y_max = *y_ticks.last().unwrap_or(&1.0);

    let left = 64.0;
    let right = w - 24.0;
    let legend_h = if data.series.len() > 1 { 26.0 } else { 0.0 };
    let bottom = h - 42.0 - legend_h;
    let plot_w = (right - left).max(40.0);
    let plot_h = (bottom - top).max(40.0);

    let x_px = |v: f64| left + ((v - x_min) / (x_max - x_min).max(1e-9)) * plot_w;
    let y_px = |v: f64| bottom - ((v - y_min) / (y_max - y_min).max(1e-9)) * plot_h;

    for &t in &x_ticks {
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

    for (si, ser) in data.series.iter().enumerate() {
        let color = xml_esc(theme.series_color(si));
        for (idx, val_opt) in ser.values.iter().enumerate() {
            if let (Some(xv), Some(yv)) = (data.numeric_x.get(idx).and_then(|v| *v), *val_opt) {
                let _ = writeln!(
                    svg,
                    "  <circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4.5\" fill=\"{color}\" fill-opacity=\"0.85\"/>",
                    x_px(xv),
                    y_px(yv)
                );
            }
        }
    }

    if data.series.len() > 1 {
        draw_bottom_legend(svg, &data.series, w, h - 18.0, theme);
    }
    Ok(())
}

fn draw_pie(
    svg: &mut String,
    data: &PreparedData,
    donut: bool,
    w: f64,
    h: f64,
    top: f64,
    theme: &RenderTheme,
) -> Result<(), DocError> {
    let first_series = &data.series[0];
    let slices: Vec<(&str, f64)> = data
        .categories
        .iter()
        .zip(&first_series.values)
        .filter_map(|(cat, v)| v.filter(|x| *x > 0.0).map(|x| (cat.as_str(), x)))
        .collect();
    let total: f64 = slices.iter().map(|(_, v)| *v).sum();
    if total <= 0.0 {
        return Err(DocError::Render("pie chart has no positive values".into()));
    }

    let legend_w = 185.0;
    let avail_w = (w - legend_w - 32.0).max(120.0);
    let avail_h = (h - top - 24.0).max(120.0);
    let r = (avail_w.min(avail_h) * 0.44).max(32.0);
    let cx = 24.0 + avail_w * 0.5;
    let cy = top + avail_h * 0.5;

    let mut angle = -PI * 0.5;
    for (idx, (_, val)) in slices.iter().enumerate() {
        let frac = *val / total;
        let sweep = frac * 2.0 * PI;
        let color = xml_esc(theme.series_color(idx));
        if slices.len() == 1 || frac >= 0.9999 {
            let _ = writeln!(
                svg,
                "  <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{color}\"/>"
            );
        } else {
            let x1 = cx + r * angle.cos();
            let y1 = cy + r * angle.sin();
            let end_angle = angle + sweep;
            let x2 = cx + r * end_angle.cos();
            let y2 = cy + r * end_angle.sin();
            let large = if sweep > PI { 1 } else { 0 };
            let _ = writeln!(
                svg,
                "  <path d=\"M {cx:.1} {cy:.1} L {x1:.1} {y1:.1} A {r:.1} {r:.1} 0 {large} 1 {x2:.1} {y2:.1} Z\" fill=\"{color}\" stroke=\"{}\" stroke-width=\"1.5\"/>",
                xml_esc(&theme.surface)
            );
        }
        if frac >= 0.05 {
            let mid = angle + sweep * 0.5;
            let lr = if donut { r * 0.74 } else { r * 0.62 };
            let lx = cx + lr * mid.cos();
            let ly = cy + lr * mid.sin() + 4.0;
            let _ = writeln!(
                svg,
                "  <text x=\"{lx:.1}\" y=\"{ly:.1}\" text-anchor=\"middle\" font-size=\"11\" font-weight=\"600\" fill=\"#FFFFFF\">{:.1}%</text>",
                frac * 100.0
            );
        }
        angle += sweep;
    }

    if donut {
        let inner_r = r * 0.52;
        let _ = writeln!(
            svg,
            "  <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{inner_r:.1}\" fill=\"{}\"/>",
            xml_esc(&theme.surface)
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"13\" font-weight=\"600\" fill=\"{}\">{}</text>",
            cy + 4.0,
            xml_esc(&theme.text),
            xml_esc(&fmt_tick(total))
        );
    }

    let lx = w - legend_w + 8.0;
    for (idx, (cat, val)) in slices.iter().enumerate() {
        let ly = top + 18.0 + idx as f64 * 22.0;
        if ly > h - 12.0 {
            break;
        }
        let color = xml_esc(theme.series_color(idx));
        let pct = (*val / total) * 100.0;
        let _ = writeln!(
            svg,
            "  <rect x=\"{lx:.1}\" y=\"{:.1}\" width=\"10\" height=\"10\" rx=\"2\" fill=\"{color}\"/>",
            ly - 9.0
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{ly:.1}\" font-size=\"11\" fill=\"{}\">{} ({pct:.1}%)</text>",
            lx + 16.0,
            xml_esc(&theme.text),
            xml_esc(&truncate_label(cat, 14))
        );
    }
    Ok(())
}

fn draw_bottom_legend(
    svg: &mut String,
    series: &[ChartSeries],
    w: f64,
    y: f64,
    theme: &RenderTheme,
) {
    let item_w = 128.0;
    let total_w = (series.len() as f64) * item_w;
    let mut x = ((w - total_w) * 0.5).max(20.0);
    for (idx, s) in series.iter().enumerate() {
        if x + 40.0 > w {
            break;
        }
        let color = xml_esc(theme.series_color(idx));
        let _ = writeln!(
            svg,
            "  <rect x=\"{x:.1}\" y=\"{:.1}\" width=\"10\" height=\"10\" rx=\"2\" fill=\"{color}\"/>",
            y - 9.0
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{y:.1}\" font-size=\"11\" fill=\"{}\">{}</text>",
            x + 15.0,
            xml_esc(&theme.text),
            xml_esc(&truncate_label(&s.name, 14))
        );
        x += item_w;
    }
}
