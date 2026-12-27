//! Built-in `.demen` office document templates and collision-free quick-insert block snippets.

use std::collections::HashSet;

use dw_doc::{Block, normalize_id, parse};

/// Document templates offered in `Tệp → Tài liệu mới từ mẫu` and the Templates drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocTemplate {
    Blank,
    MixedReport,
    ProseAndMath,
    FinanceSheet,
    SlideDeck,
}

impl DocTemplate {
    pub const ALL: [DocTemplate; 5] = [
        DocTemplate::MixedReport,
        DocTemplate::Blank,
        DocTemplate::ProseAndMath,
        DocTemplate::FinanceSheet,
        DocTemplate::SlideDeck,
    ];

    pub fn title(self) -> &'static str {
        match self {
            DocTemplate::Blank => "Tài liệu trống",
            DocTemplate::MixedReport => "Báo cáo hỗn hợp (Văn bản + Bảng + Đồ thị + Slide)",
            DocTemplate::ProseAndMath => "Ghi chú & Công thức Toán",
            DocTemplate::FinanceSheet => "Bảng tính Tài chính & Biểu đồ",
            DocTemplate::SlideDeck => "Bộ Slide Trình chiếu 16:9",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            DocTemplate::Blank => "Trang trắng Markdown mở rộng sẵn sàng soạn thảo.",
            DocTemplate::MixedReport => {
                "Kết hợp đầy đủ văn bản, bảng công thức Excel, toán LaTeX, biểu đồ, đồ thị, sơ đồ và slide 16:9."
            }
            DocTemplate::ProseAndMath => {
                "Văn bản kỹ thuật/học thuật kèm phương trình LaTeX, đồ thị hàm số và sơ đồ luồng."
            }
            DocTemplate::FinanceSheet => {
                "Bảng tính chi phí – doanh thu có công thức SUM/tỷ lệ liên kết trực tiếp biểu đồ cột."
            }
            DocTemplate::SlideDeck => {
                "Các khối :::slide 16:9 kèm ghi chú diễn giả và số liệu sống."
            }
        }
    }

    pub fn source(self) -> String {
        match self {
            DocTemplate::Blank => r#"---
demen: 1
title: "Tài liệu mới"
locale: vi-VN
storage: auto
---

# Tiêu đề tài liệu

Bắt đầu soạn nội dung hoặc bấm các nút **+ Bảng tính / + Toán / + Biểu đồ / + Slide** trên thanh công cụ để chèn thành phần hỗn hợp vào cùng tệp `.demen`.
"#
            .to_owned(),

            DocTemplate::MixedReport => r#"---
demen: 1
title: "Báo cáo Tài chính Quý 3"
locale: vi-VN
storage: auto
params:
  vat_rate: 0.1
  period: "Q3/2026"
---

# Tổng quan {{params.period}} {#sec:tong-quan .slide}

Doanh thu thực tế Quý 3 đạt **{{tbl:q3!C4 | vnd}}** ({{tbl:q3!D4 | pct1}} kế hoạch), thuế VAT dự kiến là **{{=tbl:q3!C4 * params.vat_rate | vnd}}**. Xem bảng @tbl:q3, biểu đồ @fig:chart-q3 và công thức @eq:npv.

```sheet {#tbl:q3 title="Kết quả kinh doanh Quý 3" format="B:vnd, C:vnd, D:pct1"}
| Hạng mục | Kế hoạch | Thực tế | Tỷ lệ đạt |
|---|---:|---:|---:|
| Bán lẻ | 1000000 | 1200000 | =C2/B2 |
| Doanh nghiệp | 2000000 | 2100000 | =C3/B3 |
| Tổng cộng | =SUM(B2:B3) | =SUM(C2:C3) | =C4/B4 |
```

$$
\text{NPV} = \sum_{t=0}^{n} \frac{CF_t}{(1+r)^t}
$$ {#eq:npv}

```chart {#fig:chart-q3 type="column" title="So sánh Kế hoạch và Thực tế" exclude_last="true"}
source: tbl:q3
x: Hạng mục
y: [Kế hoạch, Thực tế]
```

```plot {#fig:decay title="Biến thiên theo chu kỳ"}
domain: [-6, 6]
y1: sin(x) * exp(-0.15 * x)
```

```diagram {#fig:flow type="flowchart" title="Quy trình một tệp .demen"}
A[Dữ liệu Sheet] --> B[Tính DAG]
B --> C[Văn bản & Đồ thị]
B --> D[Slide 16:9]
```

:::slide {#slide:summary layout="split" title="Tổng kết Quý 3"}
- Tổng thực tế đạt **{{tbl:q3!C4 | vnd}}** ({{tbl:q3!D4 | pct1}} kế hoạch).
- Thuế VAT tạm tính ({{params.period}}): **{{=tbl:q3!C4 * params.vat_rate | vnd}}**.

```chart {#fig:slide-q3 type="column" title="Hiệu suất theo mảng" exclude_last="true"}
source: tbl:q3
x: Hạng mục
y: [Kế hoạch, Thực tế]
```

:::notes
Sửa 1 ô trong bảng tính sẽ tự động cập nhật văn bản, đồ thị và slide.
:::
:::
"#
            .to_owned(),

            DocTemplate::ProseAndMath => r#"---
demen: 1
title: "Ghi chú & Mô hình Toán học"
locale: vi-VN
storage: auto
---

# Phân tích mô hình {#sec:mo-hinh}

Công thức năng lượng điều hòa tắt dần được biểu diễn qua @eq:harmonic và đồ thị @fig:harmonic-plot:

$$
y(t) = A e^{-\gamma t} \cos(\omega t)
$$ {#eq:harmonic}

```plot {#fig:harmonic-plot title="Dao động tắt dần theo thời gian"}
domain: [0, 10]
y1: exp(-0.25 * x) * cos(3 * x)
```

```diagram {#fig:solve-steps type="flowchart" title="Các bước kiểm chứng"}
A[Đặt giả thiết] --> B[Viết phương trình]
B --> C[Vẽ đồ thị & Kiểm tra]
```
"#
            .to_owned(),

            DocTemplate::FinanceSheet => r#"---
demen: 1
title: "Bảng tính Ngân sách Dự án"
locale: vi-VN
storage: auto
params:
  reserve: 0.05
---

# Bảng tính Ngân sách & Chi phí

Tổng ngân sách dự kiến: **{{tbl:budget!B5 | vnd}}**, thực chi hiện tại: **{{tbl:budget!C5 | vnd}}**, quỹ dự phòng 5%: **{{=tbl:budget!C5 * params.reserve | vnd}}**.

```sheet {#tbl:budget title="Chi tiết Ngân sách" format="B:vnd, C:vnd, D:vnd"}
| Hạng mục | Dự toán | Thực chi | Chênh lệch |
|---|---:|---:|---:|
| Nhân sự | 50000000 | 48000000 | =B2-C2 |
| Hạ tầng | 15000000 | 14500000 | =B3-C3 |
| Vận hành | 10000000 | 11200000 | =B4-C4 |
| Tổng cộng | =SUM(B2:B4) | =SUM(C2:C4) | =B5-C5 |
```

```chart {#fig:budget-chart type="column" title="Dự toán vs Thực chi" exclude_last="true"}
source: tbl:budget
x: Hạng mục
y: [Dự toán, Thực chi]
```
"#
            .to_owned(),

            DocTemplate::SlideDeck => r#"---
demen: 1
title: "Thuyết trình Sản phẩm Demen"
locale: vi-VN
storage: auto
---

:::slide {#slide:cover layout="default" title="Demen — Một tệp cho mọi tài liệu"}
- Soạn văn bản, bảng tính công thức Excel, toán học, đồ thị và slide trong duy nhất tệp `.demen`.
- Mở nhanh, tính toán ngoại tuyến 100%, xuất PDF/HTML/DOCX/XLSX/PPTX khi cần.

:::notes
Giới thiệu tầm nhìn tài liệu sống hợp nhất.
:::
:::

:::slide {#slide:metrics layout="split" title="Chỉ số vận hành mẫu"}
- Hiệu suất quý hiện tại đạt **{{tbl:kpi!C3 | num1}}** điểm.

```sheet {#tbl:kpi title="Chỉ số KPI" format="B:num1, C:num1"}
| Tiêu chí | Mục tiêu | Thực đạt |
|---|---:|---:|
| Tốc độ | 90 | 95 |
| Độ ổn định | 95 | 98 |
| Trung bình | =AVERAGE(B2:B3) | =AVERAGE(C2:C3) |
```

:::notes
Dữ liệu bảng bên cạnh được tính sống ngay trong slide.
:::
:::
"#
            .to_owned(),
        }
    }
}

/// All heterogeneous block kinds insertable directly from the Office toolbar or `Chèn` menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertBlockKind {
    Heading,
    Paragraph,
    Sheet,
    Math,
    Chart,
    Plot,
    Diagram,
    Slide,
    References,
    Divider,
}

impl InsertBlockKind {
    pub const ALL: [InsertBlockKind; 10] = [
        InsertBlockKind::Heading,
        InsertBlockKind::Paragraph,
        InsertBlockKind::Sheet,
        InsertBlockKind::Math,
        InsertBlockKind::Chart,
        InsertBlockKind::Plot,
        InsertBlockKind::Diagram,
        InsertBlockKind::Slide,
        InsertBlockKind::References,
        InsertBlockKind::Divider,
    ];

    pub fn label(self) -> &'static str {
        match self {
            InsertBlockKind::Heading => "+ Tiêu đề",
            InsertBlockKind::Paragraph => "+ Văn bản",
            InsertBlockKind::Sheet => "+ Bảng tính",
            InsertBlockKind::Math => "+ Toán",
            InsertBlockKind::Chart => "+ Biểu đồ",
            InsertBlockKind::Plot => "+ Đồ thị",
            InsertBlockKind::Diagram => "+ Sơ đồ",
            InsertBlockKind::Slide => "+ Slide",
            InsertBlockKind::References => "+ Tham khảo",
            InsertBlockKind::Divider => "+ Ngắt đoạn",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            InsertBlockKind::Heading => "Tiêu đề mục (Heading)",
            InsertBlockKind::Paragraph => "Đoạn văn bản",
            InsertBlockKind::Sheet => "Bảng tính công thức (Sheet)",
            InsertBlockKind::Math => "Công thức Toán (LaTeX)",
            InsertBlockKind::Chart => "Biểu đồ dữ liệu (Chart)",
            InsertBlockKind::Plot => "Đồ thị hàm số (Plot)",
            InsertBlockKind::Diagram => "Sơ đồ quy trình (Diagram)",
            InsertBlockKind::Slide => "Slide trình chiếu 16:9",
            InsertBlockKind::References => "Danh mục Tài liệu tham khảo",
            InsertBlockKind::Divider => "Đường phân cách",
        }
    }

    /// Generates a valid `.demen` block snippet with collision-free IDs based on `source`.
    pub fn snippet_for(self, source: &str) -> String {
        let mut ids = HashSet::new();
        let mut first_sheet: Option<(String, Vec<String>)> = None;

        if let Ok(doc) = parse(source) {
            collect_ids(&doc.blocks, &mut ids, &mut first_sheet);
        }

        match self {
            InsertBlockKind::Heading => {
                let sec_id = unique_id(&ids, "sec:muc");
                format!("## Mục mới {{#{sec_id}}}")
            }
            InsertBlockKind::Paragraph => {
                if let Some((sheet_id, _)) = first_sheet {
                    format!(
                        "Đoạn phân tích mới có thể tham chiếu trực tiếp @{sheet_id} hoặc tính giá trị sống như {{{{{sheet_id}!B4 | num0}}}}."
                    )
                } else {
                    "Đoạn văn bản mới — hỗ trợ **chữ đậm**, *chữ nghiêng*, công thức nội dòng $a^2 + b^2 = c^2$ và biểu thức sống `{{=100+200}}`.".to_owned()
                }
            }
            InsertBlockKind::Sheet => {
                let sid = unique_id(&ids, "tbl:bang");
                format!(
                    "```sheet {{#{sid} title=\"Bảng tính mới\" format=\"B:num0, C:num0\"}}\n| Hạng mục | Kỳ trước | Kỳ này |\n|---|---:|---:|\n| Mục 1 | 100 | 125 |\n| Mục 2 | 200 | 240 |\n| Tổng | =SUM(B2:B3) | =SUM(C2:C3) |\n```"
                )
            }
            InsertBlockKind::Math => {
                let eq_id = unique_id(&ids, "eq:congthuc");
                format!("$$\nf(x) = \\int_0^x e^{{-t^2}}\\,dt\n$$ {{#{eq_id}}}")
            }
            InsertBlockKind::Chart => {
                let cid = unique_id(&ids, "fig:bieudo");
                if let Some((sheet_id, headers)) = first_sheet {
                    let x_col = headers
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "Hạng mục".to_owned());
                    let y_cols: Vec<String> = if headers.len() >= 3 {
                        headers[1..3].to_vec()
                    } else if headers.len() >= 2 {
                        vec![headers[1].clone()]
                    } else {
                        vec!["Giá trị".to_owned()]
                    };
                    let y_list = y_cols.join(", ");
                    format!(
                        "```chart {{#{cid} type=\"column\" title=\"Biểu đồ từ {sheet_id}\" exclude_last=\"true\"}}\nsource: {sheet_id}\nx: {x_col}\ny: [{y_list}]\n```"
                    )
                } else {
                    let sid = unique_id(&ids, "tbl:dulieu");
                    format!(
                        "```sheet {{#{sid} title=\"Dữ liệu biểu đồ\" format=\"B:num0, C:num0\"}}\n| Nhóm | Chỉ tiêu | Thực tế |\n|---|---:|---:|\n| Q1 | 100 | 115 |\n| Q2 | 120 | 130 |\n```\n\n```chart {{#{cid} type=\"column\" title=\"Biểu đồ cột\"}}\nsource: {sid}\nx: Nhóm\ny: [Chỉ tiêu, Thực tế]\n```"
                    )
                }
            }
            InsertBlockKind::Plot => {
                let pid = unique_id(&ids, "fig:dothi");
                format!(
                    "```plot {{#{pid} title=\"Đồ thị hàm số\"}}\ndomain: [-5, 5]\ny1: sin(x) + 0.5 * cos(2 * x)\n```"
                )
            }
            InsertBlockKind::Diagram => {
                let did = unique_id(&ids, "fig:sodo");
                format!(
                    "```diagram {{#{did} type=\"flowchart\" title=\"Sơ đồ quy trình\"}}\nA[Đầu vào] --> B[Xử lý]\nB --> C[Kết quả]\n```"
                )
            }
            InsertBlockKind::Slide => {
                let slid = unique_id(&ids, "slide:trinhchieu");
                format!(
                    ":::slide {{#{slid} layout=\"default\" title=\"Slide mới\"}}\n- Điểm chính thứ nhất.\n- Điểm chính thứ hai.\n\n:::notes\nGhi chú cho người thuyết trình.\n:::\n:::"
                )
            }
            InsertBlockKind::References => {
                let rid = unique_id(&ids, "sec:thamkhao");
                format!(
                    "```references {{#{rid} title=\"Tài liệu tham khảo\"}}\nsrc-01: Nguyễn Văn A (2026). Báo cáo tài liệu sống hợp nhất .demen.\nsrc-02: Trần Thị B (2025). Phân tích dữ liệu ngoại tuyến bền vững.\n```"
                )
            }
            InsertBlockKind::Divider => "---".to_owned(),
        }
    }
}

fn collect_ids(
    blocks: &[Block],
    ids: &mut HashSet<String>,
    first_sheet: &mut Option<(String, Vec<String>)>,
) {
    for block in blocks {
        match block {
            Block::Heading { id: Some(id), .. } => {
                ids.insert(normalize_id(id).to_owned());
            }
            Block::Sheet(s) => {
                ids.insert(normalize_id(&s.id).to_owned());
                if first_sheet.is_none() {
                    let headers = s.headers.iter().map(|h| h.raw.clone()).collect();
                    *first_sheet = Some((s.id.clone(), headers));
                }
            }
            Block::Chart(c) => {
                ids.insert(normalize_id(&c.id).to_owned());
            }
            Block::Plot(p) => {
                ids.insert(normalize_id(&p.id).to_owned());
            }
            Block::Diagram(d) => {
                ids.insert(normalize_id(&d.id).to_owned());
            }
            Block::MathDisplay { id: Some(id), .. } => {
                ids.insert(normalize_id(id).to_owned());
            }
            Block::Slide(slide) => {
                ids.insert(normalize_id(&slide.id).to_owned());
                collect_ids(&slide.blocks, ids, first_sheet);
            }
            Block::References(r) => {
                ids.insert(normalize_id(&r.id).to_owned());
            }
            _ => {}
        }
    }
}

fn unique_id(existing: &HashSet<String>, prefixed_base: &str) -> String {
    let bare_base = normalize_id(prefixed_base);
    if !existing.contains(bare_base) {
        return prefixed_base.to_owned();
    }
    let mut n = 2usize;
    loop {
        let candidate_bare = format!("{bare_base}_{n}");
        if !existing.contains(&candidate_bare) {
            return format!("{prefixed_base}_{n}");
        }
        n += 1;
    }
}
