use dw_doc::{
    RenderTheme, evaluate, parse, project_slides, rasterize_svg_to_bgra, render_slide_svg,
    resolve_inline_text,
};

const SLIDE_DOC: &str = r#"---
demen: 1
title: "Trình diễn .demen"
params:
  period: "Q4/2026"
---

# Bối cảnh {{params.period}} {#sec:intro .slide}

Doanh thu đạt **{{tbl:q4!C3 | vnd}}** (@tbl:q4).

```sheet {#tbl:q4 title="Doanh thu Q4" format="B:vnd, C:vnd"}
| Kênh | Kế hoạch | Thực tế |
|---|---:|---:|
| Online | 500000 | 750000 |
| Tổng | =SUM(B2:B2) | =SUM(C2:C2) |
```

:::slide {#slide:chart-view layout="split" title="So sánh Q4/2026"}
- Thực tế đạt **{{tbl:q4!C3 | vnd}}**.
- Xem @fig:q4 và @eq:roi.

```chart {#fig:q4 type="column" title="Q4 Chart" exclude_last="true"}
source: tbl:q4
x: Kênh
y: [Kế hoạch, Thực tế]
```

$$
\text{ROI} = \frac{750 - 500}{500}
$$ {#eq:roi}

:::notes
Giải trình tăng trưởng kênh Online (+50%).
:::
:::
"#;

#[test]
fn projects_slides_resolves_inlines_and_rasterizes_16_9_bgra() {
    let doc = parse(SLIDE_DOC).expect("parse ok");
    let eval = evaluate(&doc);
    let slides = project_slides(&doc, &eval);
    assert_eq!(slides.len(), 2);
    assert_eq!(slides[0].id, "sec:intro");
    assert_eq!(slides[0].title, "Bối cảnh Q4/2026");
    assert_eq!(slides[1].id, "slide:chart-view");
    assert_eq!(slides[1].title, "So sánh Q4/2026");
    assert_eq!(
        slides[1].notes.as_deref(),
        Some("Giải trình tăng trưởng kênh Online (+50%).")
    );

    if let dw_doc::Block::Paragraph { inlines, .. } = &doc.blocks[1] {
        let resolved = resolve_inline_text(inlines, &eval);
        assert!(resolved.contains("750.000 ₫"), "resolved={resolved}");
        assert!(resolved.contains("Bảng 1"), "resolved={resolved}");
    } else {
        panic!("expected paragraph");
    }

    let light = RenderTheme::light();
    let vis0 = render_slide_svg(&slides[0], 0, slides.len(), &eval, &light);
    assert_eq!((vis0.width, vis0.height), (960.0, 540.0));
    assert!(vis0.svg.contains("1 / 2"));

    let vis1 = render_slide_svg(&slides[1], 1, slides.len(), &eval, &light);
    assert_eq!((vis1.width, vis1.height), (960.0, 540.0));
    assert!(vis1.svg.contains("750.000 ₫"));
    assert!(vis1.svg.contains("2 / 2"));
    // Nested chart + math SVGs render cleanly via resvg into straight-alpha BGRA bytes
    let (w, h, bgra) = rasterize_svg_to_bgra(&vis1.svg, 1.0).expect("rasterize slide bgra");
    assert_eq!((w, h), (960, 540));
    assert_eq!(bgra.len(), (w as usize) * (h as usize) * 4);
    assert!(bgra.iter().any(|&b| b != 0));
}
