use std::collections::BTreeMap;
use std::io::Write;

use dw_doc::{
    Block, CalcError, CellVal, DEFAULT_COMPRESS_THRESHOLD, DemenContainer, DiagnosticKind,
    DocError, FormatSpec, Inline, MathSyntax, ParamValue, RefKind, StorageMode, StoragePolicy,
    edit_sheet_cell, evaluate, open_and_evaluate, open_file, parse, parse_and_evaluate, read_bytes,
    save_file, write_bytes,
};

const HYBRID_SAMPLE: &str = r#"---
demen: 1
title: "Báo cáo Tài chính Quý 3"
author: "Nguyễn Văn A"
locale: vi-VN
storage: auto
params:
  vat_rate: 0.1
  period: "Q3/2026"
  active: true
---

# Tổng quan {{params.period}} {#sec:tong-quan .slide}

Doanh thu đạt **{{tbl:q3!C4 | vnd}}**, tỷ lệ hoàn thành {{q3!D4 | pct1}} so với chỉ tiêu (@tbl:q3, @fig:chart-q3, @eq:npv). Thuế VAT ước tính là {{=tbl:q3!C4 * params.vat_rate | vnd}}.

Giá tham khảo là $100 và $200, trong khi công thức nội dòng là $r > 0$ [@src-01]. Code `{{tbl:q3!C4}}` giữ nguyên.

$$
\text{NPV} = \sum_{t=0}^{n} \frac{CF_t}{(1+r)^t}
$$ {#eq:npv}

```sheet {#tbl:tong-hop title="Tóm tắt liên bảng" format="B:vnd"}
| Chỉ tiêu | Giá trị |
|---|---|
| Tổng thực tế Q3 | =q3!C4 |
| Thuế VAT | =B2 * params.vat_rate |
```

```sheet {#tbl:q3 title="Kết quả Quý 3" format="B:vnd, C:vnd, D:pct1"}
| Hạng mục | Kế hoạch | Thực tế | Đạt |
|---|---:|---:|---:|
| Bán lẻ | 1000000 | 1200000 | =C2/B2 |
| Doanh nghiệp | 2000000 | 2100000 | =C3/B3 |
| Tổng | =SUM(B2:B3) | =SUM(C2:C3) | =C4/B4 |
```

```chart {#fig:chart-q3 type="column" title="Doanh thu Q3"}
source: tbl:q3
x: Hạng mục
y: [Kế hoạch, Thực tế]
```

```plot {#fig:wave title="Hàm suy hao"}
domain: [-10, 10]
y1: sin(x) * exp(-0.1 * x)
```

```diagram {#fig:flow type="flowchart" title="Luồng duyệt"}
A[Soạn] --> B[Duyệt]
```

```math:typst {#eq:typst-demo}
sum_(i=1)^n x_i
```

:::slide {#slide:summary layout="split" title="Tổng kết Q3"}
- Tổng thực tế đạt {{tbl:q3!C4 | vnd}}.
- Xem @tbl:q3 và @sec:tong-quan.

```sheet {#tbl:kpi-mini format="B:num2"}
| Chỉ số | Giá trị |
|---|---|
| Hệ số | =ROUND(q3!D4, 2) |
```

:::notes
Nhấn mạnh tăng trưởng mảng Bán lẻ.
:::
:::
"#;

#[test]
fn parses_and_evaluates_full_hybrid_demen_document() {
    let doc = parse(HYBRID_SAMPLE).expect("parse hybrid doc");
    assert_eq!(doc.frontmatter.version, 1);
    assert_eq!(
        doc.frontmatter.title.as_deref(),
        Some("Báo cáo Tài chính Quý 3")
    );
    assert_eq!(
        doc.frontmatter.params.get("vat_rate"),
        Some(&ParamValue::Number(0.1))
    );
    assert_eq!(
        doc.frontmatter.params.get("period"),
        Some(&ParamValue::Text("Q3/2026".to_owned()))
    );
    assert_eq!(
        doc.frontmatter.params.get("active"),
        Some(&ParamValue::Bool(true))
    );

    // Check inline math vs currency guard on paragraph 2
    let currency_para = doc.blocks.iter().find_map(|b| match b {
        Block::Paragraph { raw, inlines, .. } if raw.contains("$100") => Some(inlines),
        _ => None,
    });
    let inlines = currency_para.expect("currency paragraph");
    let math_inlines: Vec<&str> = inlines
        .iter()
        .filter_map(|i| match i {
            Inline::MathInline { body, .. } => Some(body.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(math_inlines, vec!["r > 0"]);
    assert!(
        inlines
            .iter()
            .any(|i| matches!(i, Inline::Code(c) if c == "{{tbl:q3!C4}}"))
    );
    assert!(
        inlines
            .iter()
            .any(|i| matches!(i, Inline::Citation { key, .. } if key == "src-01"))
    );

    // Check math:typst block and heading slide marker
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        Block::Heading { id: Some(id), slide_marker: true, .. } if id == "sec:tong-quan"
    )));
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        Block::MathDisplay { syntax: MathSyntax::Typst, id: Some(id), .. } if id == "eq:typst-demo"
    )));

    // Check slide parsing with nested sheet + notes
    let slide = doc
        .blocks
        .iter()
        .find_map(|b| match b {
            Block::Slide(s) => Some(s),
            _ => None,
        })
        .expect("slide present");
    assert_eq!(slide.id, "slide:summary");
    assert_eq!(slide.layout, "split");
    assert_eq!(
        slide.notes.as_deref(),
        Some("Nhấn mạnh tăng trưởng mảng Bán lẻ.")
    );

    // Evaluate out-of-order sheets, formulas, inline exprs, and refs
    let eval = evaluate(&doc);
    assert!(
        eval.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        eval.diagnostics
    );

    let tong_hop = eval.sheet("tbl:tong-hop").expect("tong-hop sheet");
    // tong-hop appears BEFORE q3 yet evaluates B2 (=q3!C4 = 3_300_000) and B3 (=B2 * 0.1 = 330_000)
    assert_eq!(tong_hop.rows[0][1].value, CellVal::Number(3_300_000.0));
    assert_eq!(tong_hop.rows[0][1].formatted, "3.300.000 ₫");
    assert_eq!(tong_hop.rows[1][1].value, CellVal::Number(330_000.0));
    assert_eq!(tong_hop.rows[1][1].formatted, "330.000 ₫");

    let q3 = eval.sheet("q3").expect("q3 sheet");
    assert_eq!(q3.rows[2][2].value, CellVal::Number(3_300_000.0));
    assert_eq!(q3.rows[2][3].formatted, "110,0%");

    let kpi_mini = eval.sheet("kpi-mini").expect("nested slide sheet");
    assert_eq!(kpi_mini.rows[0][1].value, CellVal::Number(1.1));
    assert_eq!(kpi_mini.rows[0][1].formatted, "1,10");

    // Check inline expressions including heading & slide
    let formatted_exprs: Vec<&str> = eval.exprs.iter().map(|e| e.formatted.as_str()).collect();
    assert!(formatted_exprs.contains(&"Q3/2026"));
    assert!(formatted_exprs.contains(&"3.300.000 ₫"));
    assert!(formatted_exprs.contains(&"110,0%"));
    assert!(formatted_exprs.contains(&"330.000 ₫"));

    // Cross references indexed and numbered cleanly
    let r_tbl = eval.resolve_ref(RefKind::Table, "q3").expect("tbl ref");
    assert_eq!(r_tbl.number, 2);
    assert_eq!(r_tbl.label, "Bảng 2");

    let r_fig = eval
        .resolve_ref(RefKind::Figure, "chart-q3")
        .expect("fig ref");
    assert_eq!(r_fig.number, 1);
    assert_eq!(r_fig.label, "Hình 1");

    let r_eq = eval.resolve_ref(RefKind::Equation, "npv").expect("eq ref");
    assert_eq!(r_eq.number, 1);
    assert_eq!(r_eq.label, "Phương trình (1)");

    assert!(eval.resolve_ref(RefKind::Section, "tong-quan").is_some());
}

#[test]
fn formula_engine_handles_functions_cycles_and_errors() {
    let src = r#"---
demen: 1
params:
  discount: 0.1
---
```sheet {#tbl:fn}
| Loại | SL | Đơn giá | Thành tiền | Ghi chú |
|---|---:|---:|---:|---|
| A | 2 | 100 | =B2*C2 | =IF(D2>150, "Cao", "Thấp") |
| B | 0 | 200 | =B3*C3 | =IF(B3=0, 0, C3/B3) |
| A | 3 | 150 | =B4*C4 | =ROUND(AVERAGE(D2:D4), 1) |
| Sum | =SUMIF(A2:A4, "A", D2:D4) | =COUNTIF(B2:B4, ">0") | =DIV0_CHECK | =1/0 |
```

```sheet {#tbl:fin}
| Dòng tiền | Tính toán |
|---|---|
| -1000 | =NPV(params.discount, A3:A5) |
| 400 | =IRR(A2:A5) |
| 500 | =PMT(0.01, 12, -1200) |
| 600 | =ABS(-42) |
```

```sheet {#tbl:cyc}
| V1 | V2 |
|---|---|
| =B2+1 | =A2+1 |
| =missing!A1 | =q_invalid!Z99 |
```
"#;

    let eval = parse_and_evaluate(src).expect("parse ok");
    let fn_sheet = eval.sheet("fn").expect("fn sheet");

    // IF short-circuits when B3=0 (no #DIV/0!)
    assert_eq!(fn_sheet.rows[0][4].value, CellVal::Text("Cao".to_owned()));
    assert_eq!(fn_sheet.rows[1][4].value, CellVal::Number(0.0));
    // SUMIF("A", D2:D4) = 200 + 450 = 650
    assert_eq!(fn_sheet.rows[3][1].value, CellVal::Number(650.0));
    // COUNTIF(>0) = 2
    assert_eq!(fn_sheet.rows[3][2].value, CellVal::Number(2.0));
    // Explicit =1/0 => #DIV/0!
    assert_eq!(
        fn_sheet.rows[3][4].value,
        CellVal::Error(CalcError::DivZero)
    );

    // Financial functions
    let fin = eval.sheet("fin").expect("fin sheet");
    let CellVal::Number(npv) = fin.rows[0][1].value else {
        panic!("expected NPV number, got {:?}", fin.rows[0][1].value);
    };
    let expected_npv = 400.0 / 1.1 + 500.0 / 1.21 + 600.0 / 1.331;
    assert!((npv - expected_npv).abs() < 1e-6);

    let CellVal::Number(irr) = fin.rows[1][1].value else {
        panic!("expected IRR number, got {:?}", fin.rows[1][1].value);
    };
    // Verify NPV at computed IRR is ~0
    let check_npv =
        -1000.0 + 400.0 / (1.0 + irr) + 500.0 / (1.0 + irr).powi(2) + 600.0 / (1.0 + irr).powi(3);
    assert!(check_npv.abs() < 1e-6);

    let CellVal::Number(pmt) = fin.rows[2][1].value else {
        panic!("expected PMT number");
    };
    assert!((pmt - 106.6185).abs() < 1e-3);
    assert_eq!(fin.rows[3][1].value, CellVal::Number(42.0));

    // Cycle & #REF! detection
    let cyc = eval.sheet("cyc").expect("cyc sheet");
    assert_eq!(cyc.rows[0][0].value, CellVal::Error(CalcError::Cycle));
    assert_eq!(cyc.rows[0][1].value, CellVal::Error(CalcError::Cycle));
    assert!(matches!(
        cyc.rows[1][0].value,
        CellVal::Error(CalcError::Ref(_))
    ));
    assert!(
        eval.diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::FormulaError)
    );
}

#[test]
fn subtraction_vs_hyphenated_sheet_prefix_and_missing_ref() {
    let src = r#"Đoạn văn @tbl:missing bị lỗi tham chiếu {{tbl:q1!B2 | num1}}.

```sheet {#tbl:rev-q1}
| Mục | Số |
|---|---|
| Chính | 500 |
```

```sheet {#tbl:q1}
| A | B |
|---|---|
| 100 | =A2-rev-q1!B2 |
```
"#;
    let eval = parse_and_evaluate(src).expect("parse ok");
    let q1 = eval.sheet("q1").expect("q1 sheet");
    // 100 - 500 = -400
    assert_eq!(q1.rows[0][1].value, CellVal::Number(-400.0));
    assert_eq!(eval.exprs[0].formatted, "-400,0");
    assert!(
        eval.diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::BrokenReference && d.message.contains("missing"))
    );
}

#[test]
fn surgical_edit_sheet_cell_preserves_surrounding_bytes_and_recalculates() {
    let before = concat!(
        "# Tiêu đề giữ nguyên\r\n\r\n",
        "Tổng hiện tại: **{{tbl:q3!C4 | vnd}}**.\r\n\r\n",
        "```sheet {#tbl:q3 format=\"B:vnd, C:vnd\"}\r\n",
        "| Mục | Kế hoạch | Thực tế |\r\n",
        "|---|---:|---:|\r\n",
        "| Bán lẻ | 1000 | 1200 |\r\n",
        "| Sỉ | 2000 | 2000 |\r\n",
        "| Tổng | =SUM(B2:B3) | =SUM(C2:C3) |\r\n",
        "```\r\n\r\n",
        "Đoạn cuối không thay đổi.\r\n",
    );

    // Edit row 2 ("Bán lẻ"), col 2 ("Thực tế": 1200 -> 1800)
    let after = edit_sheet_cell(before, "q3", 2, 2, "1800").expect("edit cell");
    assert!(after.starts_with(
        "# Tiêu đề giữ nguyên\r\n\r\nTổng hiện tại: **{{tbl:q3!C4 | vnd}}**.\r\n\r\n"
    ));
    assert!(after.ends_with("```\r\n\r\nĐoạn cuối không thay đổi.\r\n"));
    assert!(after.contains("| Bán lẻ | 1000 | 1800 |"));

    let eval = parse_and_evaluate(&after).expect("re-evaluate ok");
    assert_eq!(eval.exprs[0].formatted, "3.800 ₫");

    // Verify pipe escaping when editing cell text containing '|'
    let piped = edit_sheet_cell(&after, "q3", 2, 0, "Bán lẻ | Online").expect("escape pipe");
    assert!(piped.contains(r"| Bán lẻ \| Online | 1000 | 1800 |"));
    let doc = parse(&piped).expect("re-parse escaped pipe");
    let eval2 = evaluate(&doc);
    let q3 = eval2.sheet("q3").expect("q3");
    assert_eq!(q3.rows[0][0].raw, "Bán lẻ | Online");
}

#[test]
fn dual_mode_storage_round_trips_and_rejects_zip_slip() {
    // 1. Small plain text stays PlainText under Auto
    let small = DemenContainer::from_source("# Xin chào\n\nNội dung nhỏ.\n");
    let (plain_bytes, mode) =
        write_bytes(&small, StoragePolicy::default()).expect("write small plain");
    assert_eq!(mode, StorageMode::PlainText);
    assert_eq!(plain_bytes, small.source.as_bytes());
    let opened = read_bytes(&plain_bytes).expect("read plain");
    assert_eq!(opened.mode, StorageMode::PlainText);
    assert_eq!(opened.source, small.source);

    // 2. Large text >= threshold auto-compresses to ZIP
    let big_body = "Dữ liệu lặp lại cho kiểm thử nén. ".repeat(20_000);
    assert!(big_body.len() >= DEFAULT_COMPRESS_THRESHOLD);
    let big = DemenContainer::from_source(big_body.clone());
    let (zip_bytes, zip_mode) =
        write_bytes(&big, StoragePolicy::default()).expect("auto-compress large");
    assert_eq!(zip_mode, StorageMode::CompressedZip);
    assert!(zip_bytes.starts_with(b"PK\x03\x04"));
    assert!(zip_bytes.len() < big_body.len() / 10);
    let reopened_big = read_bytes(&zip_bytes).expect("read big zip");
    assert_eq!(reopened_big.mode, StorageMode::CompressedZip);
    assert_eq!(reopened_big.source, big_body);

    // 3. Binary assets force ZIP under Auto, error under PlainText
    let mut with_asset = DemenContainer {
        source: "# Tài liệu có ảnh\n".to_owned(),
        assets: BTreeMap::new(),
        mode: StorageMode::PlainText,
    };
    with_asset
        .assets
        .insert("logo.png".to_owned(), vec![0x89, b'P', b'N', b'G']);
    let err = write_bytes(&with_asset, StoragePolicy::PlainText).expect_err("must reject assets");
    assert!(matches!(err, DocError::AssetsRequireContainer));

    // Disk save/open round-trip using TempDir
    let dir = tempfile::tempdir().expect("tempdir");
    let file_path = dir.path().join("bao-cao.demen");
    let saved_mode =
        save_file(&file_path, &with_asset, StoragePolicy::default()).expect("save compressed");
    assert_eq!(saved_mode, StorageMode::CompressedZip);

    let (disk_container, disk_eval) = open_and_evaluate(&file_path).expect("open_and_evaluate");
    assert_eq!(disk_container.mode, StorageMode::CompressedZip);
    assert_eq!(
        disk_container
            .assets
            .get("assets/logo.png")
            .map(Vec::as_slice),
        Some([0x89, b'P', b'N', b'G'].as_slice())
    );
    assert!(disk_eval.diagnostics.is_empty());

    // AlwaysCompressed works for small docs too
    let always_path = dir.path().join("always.demen");
    let always_mode = save_file(&always_path, &small, StoragePolicy::AlwaysCompressed)
        .expect("always compressed");
    assert_eq!(always_mode, StorageMode::CompressedZip);
    assert_eq!(
        open_file(&always_path).expect("reopen").source,
        small.source
    );

    // 4. Zip-slip entry path traversal must be rejected
    let mut malicious_buf = Vec::new();
    {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut malicious_buf));
        let opts = zip::write::SimpleFileOptions::default();
        writer.start_file("../evil.txt", opts).unwrap();
        writer.write_all(b"pwned").unwrap();
        writer.finish().unwrap();
    }
    let slip_err = read_bytes(&malicious_buf).expect_err("reject zip-slip");
    assert!(matches!(slip_err, DocError::InvalidContainer(_)));
    let _ = FormatSpec::Auto;
}

#[test]
fn structural_office_edits_preserve_document_and_recalculate() {
    use dw_doc::{
        add_sheet_column, add_sheet_row, delete_block, delete_sheet_column, delete_sheet_row,
        insert_block_after, move_block, replace_block_source, set_sheet_column_format,
        update_frontmatter_title,
    };

    let base = r#"---
demen: 1
title: "Bản nháp"
---

# Mở đầu

Đoạn mô tả ban đầu.

```sheet {#tbl:bang title="Chi phí"}
| Hạng mục | Số tiền |
|---|---:|
| Văn phòng | 100 |
| Thuê xe | 200 |
```
"#;

    // 1. Title update
    let renamed = update_frontmatter_title(base, "Báo cáo chính thức");
    let doc = parse(&renamed).expect("parse renamed");
    assert_eq!(doc.frontmatter.title.as_deref(), Some("Báo cáo chính thức"));

    // 2. Add sheet row + column, then delete row
    let with_row = add_sheet_row(&renamed, "bang", Some(&["Điện nước", "50"])).expect("add row");
    let with_col = add_sheet_column(&with_row, "bang", "Ghi chú").expect("add col");
    let eval1 = parse_and_evaluate(&with_col).expect("eval row+col");
    let sheet1 = eval1.sheet("bang").expect("sheet bang");
    assert_eq!(sheet1.headers.len(), 3);
    assert_eq!(sheet1.rows.len(), 3);
    assert_eq!(sheet1.rows[2][0].raw, "Điện nước");
    assert_eq!(sheet1.rows[2][1].value, CellVal::Number(50.0));

    let after_del_row = delete_sheet_row(&with_col, "bang", 3).expect("delete row 3");
    let eval2 = parse_and_evaluate(&after_del_row).expect("eval del row");
    assert_eq!(eval2.sheet("bang").expect("sheet").rows.len(), 2);

    // 3. Insert block, move block, replace block, delete block
    let inserted = insert_block_after(&after_del_row, Some(1), "## Kết luận\n\nNội dung mới.")
        .expect("insert");
    let doc_ins = parse(&inserted).expect("parse inserted");
    assert!(doc_ins.blocks.len() >= 4);

    let moved = move_block(&inserted, 2, -1).expect("move block up");
    let doc_moved = parse(&moved).expect("parse moved");
    assert!(matches!(
        doc_moved.blocks[1],
        Block::Heading { level: 2, .. }
    ));

    let replaced = replace_block_source(&moved, 1, "## Tóm tắt cập nhật").expect("replace");
    assert!(replaced.contains("## Tóm tắt cập nhật"));

    let deleted = delete_block(&replaced, 1).expect("delete block");
    assert!(!deleted.contains("## Tóm tắt cập nhật"));

    // 4. Column formatting + delete_sheet_column
    let formatted = set_sheet_column_format(&after_del_row, "bang", 1, Some("vnd"))
        .expect("format col B as vnd");
    let eval_vnd = parse_and_evaluate(&formatted).expect("eval vnd");
    assert_eq!(
        eval_vnd.sheet("bang").expect("sheet").rows[0][1].formatted,
        "100 ₫"
    );

    let cleared = set_sheet_column_format(&formatted, "bang", 1, None).expect("clear format");
    assert!(!cleared.contains("format=\""));

    let del_col = delete_sheet_column(&cleared, "bang", 2).expect("delete col 2");
    let eval_del_col = parse_and_evaluate(&del_col).expect("eval del col");
    assert_eq!(eval_del_col.sheet("bang").expect("sheet").headers.len(), 2);

    // 5. Asset sanitization & deduplication
    use dw_doc::{add_asset, encode_base64, encode_bgra_to_png, mime_for_asset_path};
    let png = encode_bgra_to_png(2, 2, &[255u8; 16]).expect("encode 2x2 png");
    let mut assets = BTreeMap::new();
    let p1 = add_asset(&mut assets, "Biểu đồ Q3.PNG", png.clone());
    let p2 = add_asset(&mut assets, "Biểu đồ Q3.PNG", png);
    assert_eq!(p1, "assets/Bi-u-Q3.png");
    assert_eq!(p2, "assets/Bi-u-Q3-2.png");
    assert_eq!(mime_for_asset_path(&p1), "image/png");
    assert!(!encode_base64(b"demen").is_empty());
}

#[test]
fn citations_and_bibliography_number_resolve_diagnose_and_export() {
    use dw_doc::{DemenExportFormat, RenderTheme, export_document, resolve_inline_text};

    let doc_src = r#"---
demen: 1
title: "Báo cáo Trích dẫn"
references:
  fm-01: "Lê Văn C (2024). Tài liệu chuẩn frontmatter."
---

# Mở đầu

Theo nghiên cứu gần đây [@src-02] và phân tích tổng hợp [@src-01; @fm-01], mô hình hoạt động ổn định.

```references {#sec:refs title="Danh mục Tham khảo"}
src-01: Nguyễn Văn A (2026). Định dạng tài liệu sống .demen.
src-02: Trần Thị B (2025). Kiến trúc DAG ngoại tuyến.
```
"#;

    let doc = parse(doc_src).expect("parse citation doc");
    let eval = evaluate(&doc);
    assert!(
        eval.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        eval.diagnostics
    );
    // First-cited order: src-02 -> [1], src-01 -> [2], fm-01 -> [3]
    assert_eq!(eval.citations.len(), 3);
    assert_eq!(eval.resolve_citation("src-02").unwrap().number, 1);
    assert_eq!(eval.resolve_citation("src-01").unwrap().number, 2);
    assert_eq!(eval.resolve_citation("fm-01").unwrap().number, 3);
    assert_eq!(eval.format_citation("src-01; @fm-01"), "[2, 3]");

    if let Block::Paragraph { inlines, .. } = &doc.blocks[1] {
        let resolved = resolve_inline_text(inlines, &eval);
        assert!(resolved.contains("[1]"), "resolved={resolved}");
        assert!(resolved.contains("[2, 3]"), "resolved={resolved}");
    } else {
        panic!("expected paragraph");
    }

    // Export HTML, PDF, DOCX include numbered bibliography
    let theme = RenderTheme::light();
    let html = String::from_utf8(
        export_document(&doc, &eval, DemenExportFormat::HtmlDoc, &theme).expect("html"),
    )
    .unwrap();
    assert!(html.contains("Danh mục Tham khảo"));
    assert!(html.contains("[1] Trần Thị B (2025)"));
    assert!(html.contains("[2, 3]"));

    let pdf = export_document(&doc, &eval, DemenExportFormat::PdfDoc, &theme).expect("pdf");
    assert!(pdf.starts_with(b"%PDF-"));

    let docx = export_document(&doc, &eval, DemenExportFormat::Docx, &theme).expect("docx");
    assert!(docx.starts_with(b"PK\x03\x04"));

    // Unresolved citation emits BrokenReference diagnostic when bibliography is declared
    let broken_src =
        "---\ndemen: 1\nreferences:\n  ok-1: \"Nguồn hợp lệ\"\n---\n\nXem [@missing-99].\n";
    let broken_eval = parse_and_evaluate(broken_src).expect("parse broken");
    assert!(broken_eval.diagnostics.iter().any(|d| {
        d.kind == DiagnosticKind::BrokenReference && d.message.contains("missing-99")
    }));
}
