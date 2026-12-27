use std::collections::BTreeMap;

use dw_doc::{
    Block, ChartBlock, DiagramBlock, MathSyntax, PlotBlock, RenderTheme, Span, latex_to_typst,
    parse_and_evaluate, rasterize_svg_to_png, rasterize_svg_to_png_300dpi, render_chart,
    render_diagram, render_math, render_plot,
};

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

fn assert_valid_svg_and_png(svg: &str, w: f32, h: f32) {
    assert!(svg.contains("<svg"), "expected <svg root element");
    assert!(svg.contains("</svg>"), "expected closing </svg>");
    assert!(
        w > 1.0 && h > 1.0,
        "expected positive dimensions, got {w}x{h}"
    );

    let png_96 = rasterize_svg_to_png(svg, 1.0).expect("rasterize 96dpi");
    assert!(png_96.starts_with(PNG_MAGIC), "expected valid PNG magic");
    assert!(png_96.len() > 200);

    let png_300 = rasterize_svg_to_png_300dpi(svg).expect("rasterize 300dpi");
    assert!(png_300.starts_with(PNG_MAGIC));
    assert!(png_300.len() > png_96.len());
}

#[test]
fn translates_latex_and_renders_math_to_svg_and_png() {
    let npv_latex = r"\text{NPV} = \sum_{t=0}^{n} \frac{CF_t}{(1+r)^t} + \alpha \cdot \sqrt{x}";
    let typst = latex_to_typst(npv_latex);
    assert!(typst.contains("\"NPV\""), "typst={typst}");
    assert!(typst.contains("sum_(t=0)^(n)"), "typst={typst}");
    assert!(typst.contains("sqrt(x)"), "typst={typst}");
    assert!(typst.contains("alpha"), "typst={typst}");

    let quad = latex_to_typst(r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}");
    assert!(quad.contains("plus.minus"), "quad={quad}");
    assert!(quad.contains("sqrt("), "quad={quad}");

    let mat = latex_to_typst(r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}");
    assert!(mat.contains("mat(delim: \"(\""), "mat={mat}");

    let cases = latex_to_typst(r"f(x) = \begin{cases} x^2 & x \ge 0 \\ 0 & x < 0 \end{cases}");
    assert!(cases.contains("cases("), "cases={cases}");
    assert!(cases.contains(">="), "cases={cases}");

    let light = RenderTheme::light();
    let vis_display =
        render_math(npv_latex, MathSyntax::Latex, true, &light).expect("render latex display");
    assert!(
        vis_display.svg.contains("<path"),
        "expected glyph paths in math svg"
    );
    assert_valid_svg_and_png(&vis_display.svg, vis_display.width, vis_display.height);

    let vis_inline = render_math(
        r"\int_0^1 x^2\,dx = \frac{1}{3}",
        MathSyntax::Latex,
        false,
        &light,
    )
    .expect("render latex inline");
    assert!(vis_inline.svg.contains("<path"));
    assert_valid_svg_and_png(&vis_inline.svg, vis_inline.width, vis_inline.height);

    let vis_typst = render_math(
        r"sum_(i=1)^n x_i = alpha + beta",
        MathSyntax::Typst,
        true,
        &light,
    )
    .expect("render typst math");
    assert!(vis_typst.svg.contains("<path"));
    assert_valid_svg_and_png(&vis_typst.svg, vis_typst.width, vis_typst.height);
}

#[test]
fn renders_all_chart_types_bound_to_evaluated_sheet() {
    let doc_src = r#"
```sheet {#tbl:sales title="Doanh số theo quý"}
| Quý | Kế hoạch | Thực tế | Tỷ trọng |
|---|---:|---:|---:|
| 1 | 1000 | 1200 | 25 |
| 2 | 1500 | 1400 | 30 |
| 3 | 1800 | 2100 | 45 |
| Tổng | =SUM(B2:B4) | =SUM(C2:C4) | =SUM(D2:D4) |
```
"#;
    let eval = parse_and_evaluate(doc_src).expect("parse+eval");
    let light = RenderTheme::light();

    for kind in [
        "column", "bar", "line", "area", "pie", "donut", "scatter", "combo",
    ] {
        let mut opts = BTreeMap::new();
        opts.insert("exclude_last".to_owned(), "true".to_owned());
        let chart = ChartBlock {
            id: format!("fig-{kind}"),
            title: Some(format!("Biểu đồ {kind}")),
            chart_type: kind.to_owned(),
            source: Some("tbl:sales".to_owned()),
            x: Some("Quý".to_owned()),
            y: vec!["Kế hoạch".to_owned(), "Thực tế".to_owned()],
            options: opts,
            span: Span { start: 0, end: 0 },
        };
        let vis = render_chart(&chart, &eval, &light)
            .unwrap_or_else(|e| panic!("chart `{kind}` failed: {e}"));
        assert!(vis.svg.contains(&format!("Biểu đồ {kind}")));
        assert_valid_svg_and_png(&vis.svg, vis.width, vis.height);
    }

    // Also test dark theme palette output
    let dark = RenderTheme::dark();
    let chart = ChartBlock {
        id: "fig-dark".to_owned(),
        title: Some("Dark Mode Chart".to_owned()),
        chart_type: "column".to_owned(),
        source: Some("sales".to_owned()),
        x: None,
        y: Vec::new(),
        options: BTreeMap::new(),
        span: Span { start: 0, end: 0 },
    };
    let dark_vis = render_chart(&chart, &eval, &dark).expect("dark chart");
    assert!(dark_vis.svg.contains(&dark.surface));
    assert!(dark_vis.svg.contains(&dark.series[0]));
}

#[test]
fn renders_smooth_and_discontinuous_math_plots() {
    let light = RenderTheme::light();
    let smooth = PlotBlock {
        id: "fig:wave".to_owned(),
        title: Some("Sóng tắt dần".to_owned()),
        expressions: vec![
            "f(x) = sin(x) * exp(-0.1 * x)".to_owned(),
            "g(x) = 0.5 cos(2x)".to_owned(),
        ],
        domain: Some((-10.0, 10.0)),
        options: BTreeMap::new(),
        span: Span { start: 0, end: 0 },
    };
    let vis_smooth = render_plot(&smooth, &light).expect("smooth plot");
    assert!(vis_smooth.svg.contains("Sóng tắt dần"));
    assert_valid_svg_and_png(&vis_smooth.svg, vis_smooth.width, vis_smooth.height);

    // 1/x must split into separate subpaths across the asymptote at x = 0 (no false vertical line).
    let recip = PlotBlock {
        id: "fig:recip".to_owned(),
        title: Some("Đồ thị 1/x".to_owned()),
        expressions: vec!["1/x".to_owned()],
        domain: Some((-5.0, 5.0)),
        options: BTreeMap::new(),
        span: Span { start: 0, end: 0 },
    };
    let vis_recip = render_plot(&recip, &light).expect("1/x plot");
    let move_cmds = vis_recip.svg.matches("M ").count();
    assert!(
        move_cmds >= 2,
        "expected >= 2 discontinuous subpaths for 1/x, got svg:\n{}",
        vis_recip.svg
    );
    assert_valid_svg_and_png(&vis_recip.svg, vis_recip.width, vis_recip.height);

    // All-NaN domain must fail cleanly with DocError::Render instead of panicking.
    let invalid = PlotBlock {
        id: "fig:nan".to_owned(),
        title: None,
        expressions: vec!["sqrt(-10 - x^2)".to_owned()],
        domain: Some((-5.0, 5.0)),
        options: BTreeMap::new(),
        span: Span { start: 0, end: 0 },
    };
    assert!(render_plot(&invalid, &light).is_err());
}

#[test]
fn renders_all_diagram_types_including_cyclic_flowchart() {
    let light = RenderTheme::light();

    let flow = DiagramBlock {
        id: "fig:flow".to_owned(),
        title: Some("Chu trình biên tập".to_owned()),
        diagram_type: "flowchart".to_owned(),
        body: r#"
flowchart LR
A((Bắt đầu)) --> B[Soạn thảo]
B --> C{Đạt chuẩn?}
C -->|Đạt| D(Xuất bản)
C -.->|Sửa lại| B
"#
        .to_owned(),
        span: Span { start: 0, end: 0 },
    };
    let vis_flow = render_diagram(&flow, &light).expect("flowchart");
    assert!(vis_flow.svg.contains("Xuất bản"));
    assert_valid_svg_and_png(&vis_flow.svg, vis_flow.width, vis_flow.height);

    let seq = DiagramBlock {
        id: "fig:seq".to_owned(),
        title: Some("Luồng gọi DAG".to_owned()),
        diagram_type: "sequence".to_owned(),
        body: r#"
participant U as Người dùng
participant E as Engine
U -> E: Sửa ô C2
E -> E: Tính lại DAG
E --> U: Cập nhật {{expr}}
"#
        .to_owned(),
        span: Span { start: 0, end: 0 },
    };
    let vis_seq = render_diagram(&seq, &light).expect("sequence");
    assert!(vis_seq.svg.contains("Người dùng"));
    assert_valid_svg_and_png(&vis_seq.svg, vis_seq.width, vis_seq.height);

    let timeline = DiagramBlock {
        id: "fig:tl".to_owned(),
        title: Some("Lộ trình v0.3".to_owned()),
        diagram_type: "timeline".to_owned(),
        body: r#"
Phase 1 : Parser & Calc
Phase 2 : Math & Charts SVG
Phase 3 : Lipos Live Editor
"#
        .to_owned(),
        span: Span { start: 0, end: 0 },
    };
    let vis_tl = render_diagram(&timeline, &light).expect("timeline");
    assert!(vis_tl.svg.contains("Phase 2"));
    assert_valid_svg_and_png(&vis_tl.svg, vis_tl.width, vis_tl.height);

    let mindmap = DiagramBlock {
        id: "fig:mm".to_owned(),
        title: Some("Cấu trúc .demen".to_owned()),
        diagram_type: "mindmap".to_owned(),
        body: r#"
Tài liệu .demen
  Văn bản
    Markdown mở rộng
    Tham chiếu chéo
  Dữ liệu
    Bảng tính DAG
    Đồ thị SVG
  Trình chiếu
    Slide 16:9
"#
        .to_owned(),
        span: Span { start: 0, end: 0 },
    };
    let vis_mm = render_diagram(&mindmap, &light).expect("mindmap");
    assert!(vis_mm.svg.contains("Bảng tính DAG"));
    assert_valid_svg_and_png(&vis_mm.svg, vis_mm.width, vis_mm.height);

    // Ensure no unused import warning on Block while checking parsed blocks can render directly
    let _ = std::mem::size_of::<Block>();
}
