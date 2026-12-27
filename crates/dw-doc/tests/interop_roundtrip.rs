use dw_doc::{
    CellVal, DemenExportFormat, RenderTheme, evaluate, export_document, import_csv_to_demen,
    import_docx_bytes_to_demen, import_pptx_bytes_to_demen, import_xlsx_bytes_to_demen, parse,
    parse_and_evaluate, project_slides, sheet_to_html_table, sheet_to_tsv, smart_paste_to_demen,
};

const INTEROP_SAMPLE: &str = r#"---
demen: 1
title: "Báo cáo Hỗn hợp Interop"
author: "Nhóm Demen"
locale: vi-VN
params:
  tax: 0.1
---

# Tóm tắt điều hành

Doanh thu đạt **{{tbl:q3!C4 | vnd}}** và lợi nhuận đạt **{{tbl:q3!D4 | pct1}}**.

```sheet {#tbl:q3 title="Số liệu Q3" format="B:vnd, C:vnd, D:pct1"}
| Mảng | Kế hoạch | Thực tế | Đạt |
|---|---:|---:|---:|
| Bán lẻ | 1000000 | 1200000 | =C2/B2 |
| Doanh nghiệp | 2000000 | 2100000 | =C3/B3 |
| Tổng | =SUM(B2:B3) | =SUM(C2:C3) | =C4/B4 |
```

$$
\text{NPV} = \sum_{t=0}^{n} \frac{CF_t}{(1+r)^t}
$$ {#eq:npv}

```chart {#fig:q3 type="column" title="Doanh thu Q3" exclude_last="true"}
source: tbl:q3
x: Mảng
y: [Kế hoạch, Thực tế]
```

:::slide {#slide:overview layout="split" title="Tổng quan Quý 3"}
- Tổng thực tế đạt **{{tbl:q3!C4 | vnd}}**.
- Hoàn thành **{{tbl:q3!D4 | pct1}}** kế hoạch.

```sheet {#tbl:kpi title="Chỉ số KPI"}
| Chỉ tiêu | Giá trị |
|---|---|
| VAT | =q3!C4 * params.tax |
```

```chart {#fig:slide-q3 type="column" title="Biểu đồ Slide" exclude_last="true"}
source: tbl:q3
x: Mảng
y: [Kế hoạch, Thực tế]
```

:::notes
Ghi chú diễn giả quan trọng cho ban giám đốc.
:::
:::
"#;

#[test]
fn smart_paste_and_tsv_round_trip_preserve_formulas_and_html() {
    let tsv = "Sản phẩm\tSL\tĐơn giá\tThành tiền\nBút\t10\t5000\t=B2*C2\nVở\t5\t12000\t=B3*C3\nTổng\t=SUM(B2:B3)\t\t=SUM(D2:D3)";
    let pasted = smart_paste_to_demen(tsv, "order");
    assert!(pasted.contains("```sheet {#tbl:order}"));

    let eval = parse_and_evaluate(&pasted).expect("evaluate pasted sheet");
    let sheet = eval.sheet("order").expect("order sheet");
    assert_eq!(sheet.rows[0][3].value, CellVal::Number(50_000.0));
    assert_eq!(sheet.rows[2][3].value, CellVal::Number(110_000.0));

    let back_tsv = sheet_to_tsv(sheet, true);
    assert!(back_tsv.contains("=B2*C2"));
    assert!(back_tsv.contains("=SUM(D2:D3)"));

    let html_tbl = sheet_to_html_table(sheet);
    assert!(html_tbl.contains("<table>"));
    assert!(html_tbl.contains("110000"));

    // HTML paste from Excel/Word table
    let html_paste =
        "<table><tr><th>Hạng mục</th><th>Điểm</th></tr><tr><td>Toán</td><td>9.5</td></tr></table>";
    let md_tbl = smart_paste_to_demen(html_paste, "scores");
    assert!(md_tbl.contains("```sheet {#tbl:scores}"));
    assert!(md_tbl.contains("| Toán | 9.5 |"));

    // Word prose HTML paste
    let word_html = "<h1>Tiêu đề chính</h1><p>Đoạn văn có <strong>chữ đậm</strong> và &amp; ký tự.</p><ul><li>Ý một</li></ul>";
    let md_prose = smart_paste_to_demen(word_html, "p1");
    assert!(md_prose.contains("# Tiêu đề chính"));
    assert!(md_prose.contains("**chữ đậm**"));
    assert!(md_prose.contains("- Ý một"));
}

#[test]
fn csv_import_handles_quotes_and_semicolon_delimiters() {
    let csv =
        "\u{FEFF}\"Tên\";\"Doanh số\";\"Ghi chú\"\n\"Công ty \"\"An Bình\"\"\";1500;\"A, B\"\n";
    let demen = import_csv_to_demen(csv, "Bảng CSV");
    let eval = parse_and_evaluate(&demen).expect("parse csv demen");
    let sheet = eval.sheet("data").expect("data sheet");
    assert_eq!(sheet.rows[0][0].raw, "Công ty \"An Bình\"");
    assert_eq!(sheet.rows[0][1].value, CellVal::Number(1500.0));
    assert_eq!(sheet.rows[0][2].raw, "A, B");
}

#[test]
fn xlsx_docx_and_pptx_round_trip_preserve_structure_and_formulas() {
    let doc = parse(INTEROP_SAMPLE).expect("parse");
    let eval = evaluate(&doc);
    let theme = RenderTheme::light();

    // 1. XLSX deterministic export -> import -> re-evaluate formulas
    let xlsx_a =
        export_document(&doc, &eval, DemenExportFormat::Xlsx, &theme).expect("export xlsx");
    let xlsx_b =
        export_document(&doc, &eval, DemenExportFormat::Xlsx, &theme).expect("export xlsx 2");
    assert_eq!(xlsx_a, xlsx_b, "xlsx output must be deterministic");
    assert!(xlsx_a.starts_with(b"PK\x03\x04"));

    let imported_xlsx = import_xlsx_bytes_to_demen(&xlsx_a, "Imported XLSX").expect("import xlsx");
    assert!(imported_xlsx.contains("=SUM(B2:B3)"));
    assert!(imported_xlsx.contains("=C2/B2"));
    let eval_xlsx = parse_and_evaluate(&imported_xlsx).expect("eval imported xlsx");
    let q3_rt = eval_xlsx.sheet("q3").expect("q3 round-trip sheet");
    assert_eq!(q3_rt.rows[2][2].value, CellVal::Number(3_300_000.0));
    let kpi_rt = eval_xlsx.sheet("kpi").expect("kpi round-trip sheet");
    assert_eq!(kpi_rt.rows[0][0].raw, "VAT");

    // 2. DOCX deterministic export -> import -> verify headings, prose & tables
    let docx_a =
        export_document(&doc, &eval, DemenExportFormat::Docx, &theme).expect("export docx");
    let docx_b =
        export_document(&doc, &eval, DemenExportFormat::Docx, &theme).expect("export docx 2");
    assert_eq!(docx_a, docx_b, "docx output must be deterministic");
    assert!(docx_a.starts_with(b"PK\x03\x04"));

    let imported_docx = import_docx_bytes_to_demen(&docx_a, "Imported DOCX").expect("import docx");
    assert!(imported_docx.contains("# Tóm tắt điều hành"));
    assert!(imported_docx.contains("3.300.000 ₫"));
    assert!(imported_docx.contains("```sheet"));

    // 3. PPTX deterministic export -> import -> verify slides, bullets, tables & speaker notes
    let pptx_a =
        export_document(&doc, &eval, DemenExportFormat::Pptx, &theme).expect("export pptx");
    let pptx_b =
        export_document(&doc, &eval, DemenExportFormat::Pptx, &theme).expect("export pptx 2");
    assert_eq!(pptx_a, pptx_b, "pptx output must be deterministic");
    assert!(pptx_a.starts_with(b"PK\x03\x04"));

    let imported_pptx = import_pptx_bytes_to_demen(&pptx_a, "Imported PPTX").expect("import pptx");
    assert!(imported_pptx.contains("Tổng quan Quý 3"));
    assert!(imported_pptx.contains("3.300.000 ₫"));
    assert!(imported_pptx.contains(":::notes"));
    assert!(imported_pptx.contains("Ghi chú diễn giả quan trọng cho ban giám đốc."));
    let pptx_doc = parse(&imported_pptx).expect("parse imported pptx");
    let pptx_slides = project_slides(&pptx_doc, &evaluate(&pptx_doc));
    assert_eq!(pptx_slides.len(), 1);
}

#[test]
fn pdf_and_html_exports_render_deterministically_for_docs_and_slides() {
    let doc = parse(INTEROP_SAMPLE).expect("parse");
    let eval = evaluate(&doc);
    let theme = RenderTheme::light();

    let pdf_doc_a =
        export_document(&doc, &eval, DemenExportFormat::PdfDoc, &theme).expect("pdf doc");
    let pdf_doc_b =
        export_document(&doc, &eval, DemenExportFormat::PdfDoc, &theme).expect("pdf doc 2");
    assert!(pdf_doc_a.starts_with(b"%PDF-"));
    assert_eq!(pdf_doc_a, pdf_doc_b, "PDF doc must be byte-deterministic");
    assert!(pdf_doc_a.len() > 2_000);

    let pdf_slides =
        export_document(&doc, &eval, DemenExportFormat::PdfSlides, &theme).expect("pdf slides");
    assert!(pdf_slides.starts_with(b"%PDF-"));
    assert!(pdf_slides.len() > 2_000);

    let html_doc = String::from_utf8(
        export_document(&doc, &eval, DemenExportFormat::HtmlDoc, &theme).expect("html doc"),
    )
    .unwrap();
    assert!(html_doc.contains("data-theme=\"light\""));
    assert!(html_doc.contains("<svg"));
    assert!(html_doc.contains("3.300.000 ₫"));

    let html_slides = String::from_utf8(
        export_document(&doc, &eval, DemenExportFormat::HtmlSlides, &theme).expect("html slides"),
    )
    .unwrap();
    assert!(html_slides.contains("section class=\"slide active\""));
    assert!(html_slides.contains("Ghi chú diễn giả quan trọng"));
    assert!(html_slides.contains("<svg"));
}

#[test]
fn embedded_assets_and_rich_prose_export_to_all_formats_and_reimport_from_docx_pptx() {
    use std::collections::BTreeMap;
    use std::io::Cursor;

    use dw_doc::{
        StorageMode, add_asset, encode_bgra_to_png, export_document_with_assets,
        format_inline_math_unicode, import_docx_bytes_to_container, import_pptx_bytes_to_container,
        insert_sheet_row_at, prune_unused_assets,
    };

    // Build a real 12x12 PNG and a tiny SVG asset
    let mut bgra = Vec::with_capacity(12 * 12 * 4);
    for _ in 0..(12 * 12) {
        bgra.extend_from_slice(&[200, 120, 60, 255]);
    }
    let png = encode_bgra_to_png(12, 12, &bgra).expect("encode png");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="#254E70"/></svg>"##;

    let mut assets = BTreeMap::new();
    let png_path = add_asset(&mut assets, "hero.png", png);
    let svg_path = add_asset(&mut assets, "badge.svg", svg.to_vec());

    let rich_src = format!(
        r#"---
demen: 1
title: "Tài liệu Giàu Định Dạng"
---

# Phân tích

Đoạn văn có **chữ đậm**, *chữ nghiêng*, `mã nội dòng`, và toán $\alpha + \beta \le \gamma^2$.

- Ý thứ nhất với **nhấn mạnh**
- Ý thứ hai

1. Bước một
2. Bước hai

> Trích dẫn nổi bật.

![Ảnh PNG]({png_path})

![Biểu tượng SVG]({svg_path})

:::slide {{#slide:media layout="split" title="Slide có ảnh"}}
- Điểm nhấn **quan trọng** với $x^2 + y^2$.

![Ảnh trong slide]({png_path})
:::
"#
    );

    let doc = parse(&rich_src).expect("parse rich doc");
    let eval = evaluate(&doc);
    let theme = RenderTheme::light();

    // 1. HTML Document: rich tags + embedded PNG & SVG data URIs, no raw **
    let html = String::from_utf8(
        export_document_with_assets(&doc, &eval, DemenExportFormat::HtmlDoc, &theme, &assets)
            .expect("html with assets"),
    )
    .unwrap();
    assert!(html.contains("<strong>chữ đậm</strong>"), "html={html}");
    assert!(html.contains("<em>chữ nghiêng</em>"), "html={html}");
    assert!(html.contains("<ul><li>"), "html={html}");
    assert!(html.contains("<ol><li>"), "html={html}");
    assert!(html.contains("<blockquote>"), "html={html}");
    assert!(html.contains("data:image/png;base64,"));
    assert!(html.contains("data:image/svg+xml;base64,"));
    assert!(!html.contains("**chữ đậm**"));

    // 2. PDF Doc & PDF Slides: embed assets & remain deterministic
    let pdf_doc_with =
        export_document_with_assets(&doc, &eval, DemenExportFormat::PdfDoc, &theme, &assets)
            .expect("pdf doc with assets");
    let pdf_doc_with_2 =
        export_document_with_assets(&doc, &eval, DemenExportFormat::PdfDoc, &theme, &assets)
            .expect("pdf doc with assets 2");
    let pdf_doc_empty =
        export_document(&doc, &eval, DemenExportFormat::PdfDoc, &theme).expect("pdf doc no assets");
    assert!(pdf_doc_with.starts_with(b"%PDF-"));
    assert_eq!(pdf_doc_with, pdf_doc_with_2);
    assert!(
        pdf_doc_with.len() > pdf_doc_empty.len(),
        "PDF with embedded images must be larger than without"
    );

    let pdf_slides_with =
        export_document_with_assets(&doc, &eval, DemenExportFormat::PdfSlides, &theme, &assets)
            .expect("pdf slides with assets");
    let pdf_slides_empty = export_document(&doc, &eval, DemenExportFormat::PdfSlides, &theme)
        .expect("pdf slides no assets");
    assert!(pdf_slides_with.starts_with(b"%PDF-"));
    assert!(pdf_slides_with.len() > pdf_slides_empty.len());

    // 3. DOCX: embeds PNGs into word/media/ & re-imports them into DemenContainer.assets
    let docx_bytes =
        export_document_with_assets(&doc, &eval, DemenExportFormat::Docx, &theme, &assets)
            .expect("docx with assets");
    {
        let mut z = zip::ZipArchive::new(Cursor::new(&docx_bytes)).expect("docx zip");
        let names: Vec<String> = (0..z.len())
            .map(|i| z.by_index(i).unwrap().name().to_owned())
            .collect();
        assert!(
            names.iter().any(|n| n.starts_with("word/media/")),
            "expected word/media/* in docx: {names:?}"
        );
    }
    let docx_container =
        import_docx_bytes_to_container(&docx_bytes, "Reimported DOCX").expect("import docx");
    assert_eq!(docx_container.mode, StorageMode::CompressedZip);
    assert!(
        !docx_container.assets.is_empty(),
        "expected extracted assets from docx"
    );
    assert!(docx_container.source.contains("](assets/"));

    // 4. PPTX: embeds PNG into ppt/media/, no raw ** in slide XML, and re-imports images
    let pptx_bytes =
        export_document_with_assets(&doc, &eval, DemenExportFormat::Pptx, &theme, &assets)
            .expect("pptx with assets");
    {
        let mut z = zip::ZipArchive::new(Cursor::new(&pptx_bytes)).expect("pptx zip");
        let mut has_media = false;
        let mut slide1_xml = String::new();
        for i in 0..z.len() {
            let mut f = z.by_index(i).unwrap();
            if f.name().starts_with("ppt/media/") {
                has_media = true;
            }
            if f.name() == "ppt/slides/slide1.xml" {
                std::io::Read::read_to_string(&mut f, &mut slide1_xml).unwrap();
            }
        }
        assert!(has_media, "expected ppt/media/* in pptx");
        assert!(!slide1_xml.contains("**quan trọng**"));
        assert!(slide1_xml.contains("quan trọng"));
    }
    let pptx_container =
        import_pptx_bytes_to_container(&pptx_bytes, "Reimported PPTX").expect("import pptx");
    assert_eq!(pptx_container.mode, StorageMode::CompressedZip);
    assert!(
        !pptx_container.assets.is_empty(),
        "expected extracted assets from pptx"
    );
    assert!(pptx_container.source.contains("](assets/"));

    // 5. Helper sanity: prune_unused_assets, insert_sheet_row_at, format_inline_math_unicode
    assert_eq!(
        format_inline_math_unicode(r"\alpha + \beta \le \gamma^2"),
        "α + β ≤ γ²"
    );

    let mut prune_map = assets.clone();
    let pruned = prune_unused_assets("Only keeps hero.png!", &mut prune_map);
    assert_eq!(pruned, 1);
    assert_eq!(prune_map.len(), 1);
    assert!(prune_map.contains_key(&png_path));

    let inserted = insert_sheet_row_at(
        INTEROP_SAMPLE,
        "tbl:q3",
        2,
        Some(&["Online", "500000", "600000", "=C2/B2"]),
    )
    .expect("insert row at 2");
    let ev_ins = parse_and_evaluate(&inserted).expect("eval inserted");
    let sh = ev_ins.sheet("tbl:q3").expect("q3");
    assert_eq!(sh.rows.len(), 4);
    assert_eq!(sh.rows[0][0].raw, "Online");
}
