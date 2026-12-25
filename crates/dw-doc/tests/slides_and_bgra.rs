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

#[test]
fn embeds_zip_png_asset_into_slide_svg_and_rasterizes_cleanly() {
    use std::collections::BTreeMap;
    use dw_doc::{add_asset, encode_bgra_to_png, render_slide_svg_with_assets};

    // Build a solid 8x8 BGRA image and encode to PNG
    let mut raw_bgra = Vec::with_capacity(8 * 8 * 4);
    for _ in 0..64 {
        raw_bgra.extend_from_slice(&[210, 106, 94, 255]);
    }
    let png = encode_bgra_to_png(8, 8, &raw_bgra).expect("encode png");
    assert!(png.starts_with(b"\x89PNG"));

    let mut assets = BTreeMap::new();
    let asset_path = add_asset(&mut assets, "C:/tmp/My Photo!.PNG", png);
    assert_eq!(asset_path, "assets/My-Photo.png");

    let src = format!(
        ":::slide {{#slide:img-demo title=\"Ảnh minh họa\"}}\n- Xem hình đính kèm bên phải.\n\n![Ảnh báo cáo]({asset_path})\n:::\n"
    );
    let doc = parse(&src).expect("parse ok");
    let eval = evaluate(&doc);
    let slides = project_slides(&doc, &eval);
    assert_eq!(slides.len(), 1);

    let vis = render_slide_svg_with_assets(
        &slides[0],
        0,
        slides.len(),
        &eval,
        &RenderTheme::light(),
        &assets,
    );
    assert!(vis.svg.contains("data:image/png;base64,"));
    let (w, h, bgra) = rasterize_svg_to_bgra(&vis.svg, 1.0).expect("rasterize slide with png");
    assert_eq!((w, h), (960, 540));
    assert_eq!(bgra.len(), 960 * 540 * 4);
}
