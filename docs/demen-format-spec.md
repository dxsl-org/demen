# Đặc tả định dạng `.demen` (v1.0)

Định dạng `.demen` là **tài liệu sống hợp nhất (unified living document)** dựa trên **siêu tập của Markdown (Markdown Superset)**, cho phép lưu trữ và tính toán đồng thời trong một tệp duy nhất: văn bản có cấu trúc, bảng tính với công thức kiểu Excel, biểu thức nội suy phản ứng (reactive), công thức toán học, đồ thị dữ liệu, đồ thị hàm số, sơ đồ cấu trúc và slide trình chiếu 16:9.

Tương thích ngược với hệ sinh thái Office (Word / Excel / PowerPoint) được đặt ở tầng **cầu nối nhập/xuất và sao chép/dán thông minh**, không biến `.demen` thành bản sao của định dạng nhị phân OOXML.

---

## 1. Mục tiêu thiết kế

1. **Siêu tập chuẩn của Markdown:** Mọi tệp `.md` hợp lệ đều là tệp `.demen` hợp lệ.
2. **Thân thiện với con người, Git và AI:** Ở chế độ văn bản thuần UTF-8, người dùng có thể đọc/sửa trực tiếp bằng trình soạn thảo bất kỳ, diff sạch trên Git, và AI agent có thể sinh/biên tập chính xác.
3. **Một nguồn sự thật (Single Source of Truth):** Giá trị bảng tính được engine thuần Rust tính toán theo đồ thị phụ thuộc (DAG). Các biểu thức nội suy `{{...}}` trong đoạn văn, tiêu đề, đồ thị và slide tự động lấy kết quả mới nhất — không bao giờ lệch số liệu giữa bảng và chữ.
4. **Chỉnh sửa bảo toàn vị trí (Lossless Source-Span Editing):** Bộ phân tích cú pháp lưu chính xác vị trí byte (`Span`) của từng ô bảng tính; thao tác sửa trực tiếp trên giao diện bảng chỉ thay đúng ô mục tiêu, giữ nguyên toàn bộ định dạng và nội dung xung quanh.

---

## 2. Cơ chế lưu trữ hai chế độ (Dual-Mode Storage)

Cả hai chế độ đều dùng cùng phần mở rộng **`.demen`**. Khi mở tệp, Demen tự động nhận diện dựa trên **magic bytes**: nếu bắt đầu bằng chữ ký ZIP (`PK\x03\x04` hoặc `PK\x05\x06`) thì đọc như gói nén; ngược lại giải mã trực tiếp là văn bản UTF-8.

| Chế độ | Khi nào dùng | Cấu trúc bên trong |
|---|---|---|
| **Plain UTF-8 Text** *(mặc định)* | Tài liệu chỉ chứa văn bản/bảng/công thức/đồ thị khai báo và kích thước nguồn `< 512 KiB` (`524.288` bytes) | Toàn bộ nội dung là UTF-8 thuần, có YAML frontmatter ở đầu. |
| **Compressed ZIP Container** | Tự động bật khi nguồn `>= 512 KiB`, khi có nhúng tệp nhị phân đính kèm (`assets/*`), hoặc người dùng chọn `AlwaysCompressed` | Gói ZIP (nén Deflate, timestamp chuẩn hóa để quyết định byte-for-byte) gồm:<br>• `manifest.json` (metadata phiên bản, checksum SHA-256, danh sách asset)<br>• `document.demen` (toàn bộ mã nguồn UTF-8)<br>• `assets/...` (ảnh/media đính kèm tùy chọn) |

Chính sách lưu trữ trong API (`StoragePolicy`):
- `Auto { threshold_bytes }` (mặc định `512 KiB`): tự chuyển sang ZIP nếu kích thước văn bản đạt ngưỡng hoặc có `assets`.
- `PlainText`: bắt buộc lưu văn bản thuần (trả lỗi tường minh `AssetsRequireContainer` nếu đang có binary `assets` thay vì âm thầm làm mất dữ liệu).
- `AlwaysCompressed`: luôn đóng gói ZIP bất kể kích thước nhỏ.

---

## 3. Cú pháp `.demen` v1.0

### 3.1. YAML Frontmatter & Biến dùng chung (`params`)

Đặt ở đầu tệp giữa hai dấu `---`:

```yaml
---
demen: 1
title: "Báo cáo kết quả Quý 3"
author: "Nguyễn Văn A"
locale: vi-VN
storage: auto
params:
  vat_rate: 0.10
  exchange_usd: 25400
  period: "Q3/2026"
---
```

Biến trong `params` có thể dùng trực tiếp trong công thức bảng tính (`=C2 * params.vat_rate`) hoặc trong văn bản (`{{params.period}}`).

### 3.2. Header thuộc tính mở rộng

Các khối và tiêu đề có thể gắn chuỗi thuộc tính trong `{...}`:
- `#id`: định danh duy nhất (dùng để tham chiếu `@tbl:q3`, `@fig:chart1`, `@eq:npv`, `@sec:intro`).
- `.class`: đánh dấu ngữ nghĩa (ví dụ `{.slide}` để chiếu trực tiếp một đề mục ở chế độ Presentation).
- `key="value"` hoặc `key=value`: thuộc tính cấu hình như `title="..."`, `format="..."`, `layout="..."`.

### 3.3. Bảng tính sống (` ```sheet `)

Dùng fence `sheet` kèm bảng pipe Markdown:

````markdown
```sheet {#tbl:q3 title="Doanh thu Quý 3" format="B:vnd, C:vnd, D:pct1"}
| Hạng mục     | Kế hoạch    | Thực tế     | Tỷ lệ đạt |
|--------------|------------:|------------:|----------:|
| Bán lẻ       | 1000000000  | 1180000000  | =C2/B2    |
| Doanh nghiệp | 2000000000  | 2150000000  | =C3/B3    |
| Tổng cộng    | =SUM(B2:B3) | =SUM(C2:C3) | =C4/B4    |
```
````

Quy ước tọa độ ô theo chuẩn Excel:
- **Hàng 1 (`row = 1`)** là dòng tiêu đề cột (`A1`, `B1`, `C1`, ...).
- **Hàng dữ liệu bắt đầu từ `row = 2`** (`A2`, `B2`, `C2`, ...).
- Công thức bắt đầu bằng `=`, hỗ trợ:
  - Phép toán số học `+`, `-`, `*`, `/`, `^`, dấu âm/dương một ngôi, nối chuỗi `&`, so sánh `=`, `<>`, `<`, `<=`, `>`, `>=`.
  - Tham chiếu cùng bảng (`B2`, `B2:B10`) và tham chiếu chéo giữa các bảng (`q3!C4`, `tbl:q3!C4`, `q3!B2:B5`), không phụ thuộc thứ tự xuất hiện trong tài liệu.
  - Tham số frontmatter (`params.vat_rate`).
  - Tập hàm dựng sẵn: `SUM`, `AVERAGE`/`AVG`, `MIN`, `MAX`, `COUNT`, `COUNTA`, `IF`, `AND`, `OR`, `NOT`, `ROUND`, `ABS`, `SQRT`, `POW`, `LN`, `LOG10`, `EXP`, `FLOOR`, `CEIL`, `SUMIF`, `COUNTIF`, `NPV`, `PMT`, `IRR`, `CONCAT`, `LEN`.
  - Lỗi chuẩn: `#DIV/0!`, `#REF!`, `#NAME?`, `#VALUE!`, `#CYCLE!`, `#SYNTAX!`.

### 3.4. Biểu thức nội suy phản ứng (`{{expr}}`)

Chèn kết quả sống vào đoạn văn bản, tiêu đề hoặc slide:

- Tham chiếu ô: `{{tbl:q3!C4 | vnd}}` hoặc `{{q3!D4 | pct1}}`
- Tham số: `{{params.period}}`
- Biểu thức tính toán: `{{=tbl:q3!C4 - tbl:q3!B4 | vnd}}`

Định dạng hiển thị (`FormatSpec`):
- `vnd`: định dạng tiền Việt Nam chuẩn dấu `.` nghìn, `,` thập phân (`3.330.000.000 ₫`).
- `usd`: định dạng USD (`$1,234.56`).
- `int`: số nguyên có phân tách nghìn (`3.330`).
- `num` / `numN` (ví dụ `num2`): số thập phân `N` chữ số (`1.234,50`).
- `pct` / `pctN` (ví dụ `pct1`): nhân 100 kèm ký hiệu phần trăm (`111,0%`).
- Mặc định (`Auto`): giữ nguyên kiểu số/chuỗi tự nhiên.

### 3.5. Công thức toán học (`$...$`, `$$...$$`, ` ```math:typst `)

- **Mặc định dùng cú pháp LaTeX:**
  - Nội dòng: `Khi $r > 0$, chuỗi hội tụ...` (bộ phân tích tránh nhận nhầm ký hiệu tiền tệ như `$100` hoặc `$1,200` bằng quy tắc không khoảng trắng ngay sau `$` mở và trước `$` đóng, không vượt qua dòng trống).
  - Hiển thị khối:
    ```markdown
    $$
    \text{NPV} = \sum_{t=0}^{n} \frac{CF_t}{(1+r)^t}
    $$ {#eq:npv}
    ```
- **Mở rộng Typst nguyên bản:** dùng fence ```` ```math:typst {#eq:t1} ```` khi cần viết trực tiếp cú pháp toán Typst.

### 3.6. Đồ thị dữ liệu (` ```chart `), Đồ thị hàm số (` ```plot `) & Sơ đồ (` ```diagram `)

````markdown
```chart {#fig:rev-q3 type="column" title="So sánh Kế hoạch và Thực tế"}
source: tbl:q3
x: Hạng mục
y: [Kế hoạch, Thực tế]
```

```plot {#fig:wave title="Sóng tắt dần"}
domain: [-10, 10]
y1: sin(x) * exp(-0.1 * x)
```

```diagram {#fig:flow type="flowchart" title="Quy trình phê duyệt"}
A[Soạn .demen] --> B{Kiểm tra công thức}
B -->|Hợp lệ| C[Xuất bản đồng bộ]
```
````

### 3.7. Slide trình chiếu (`:::slide` & `{.slide}`)

````markdown
:::slide {#slide:summary layout="split" title="Tổng kết Quý 3"}
- Tổng doanh thu đạt **{{tbl:q3!C4 | vnd}}** ({{tbl:q3!D4 | pct1}}).
- Xem chi tiết tại @tbl:q3 và @fig:rev-q3.

:::notes
Nhấn mạnh động lực tăng trưởng đến từ mảng Bán lẻ (+18%).
:::
:::
````

Ngoài khối `:::slide`, bất kỳ tiêu đề nào gắn `{.slide}` đều có thể được trình chiếu trực tiếp ở chế độ Presentation.

### 3.8. Tham chiếu chéo & Trích dẫn

- Tham chiếu tự động đánh số: `@tbl:<id>` (`Bảng N`), `@fig:<id>` (`Hình N`), `@eq:<id>` (`Phương trình (N)`), `@sec:<id>`.
- Trích dẫn nguồn tham khảo: `[@src-01]` hoặc đa trích dẫn `[@src-01; @src-02]`. Khi tài liệu khai báo danh mục nguồn trong frontmatter `references:` hoặc khối ```` ```references ````:

````markdown
```references {#sec:thamkhao title="Tài liệu tham khảo"}
src-01: Nguyễn Văn A (2026). Báo cáo tài liệu sống hợp nhất .demen.
src-02: Trần Thị B (2025). Phân tích dữ liệu ngoại tuyến bền vững.
```
````

Demen tự động đánh số `[1]`, `[2]` theo thứ tự xuất hiện trích dẫn đầu tiên, kiểm tra khóa trích dẫn thiếu (báo `BrokenReference`) và kết xuất đồng bộ mục **Tài liệu tham khảo** trên giao diện tài liệu, HTML, PDF và DOCX.

---

## 4. Tương thích ngược với Office & Phạm vi triển khai (`v0.0.1`)

| Phase | Phạm vi | Trạng thái |
|---|---|---|
| **Phase 1** | Đặc tả `.demen` + `crates/dw-doc`: AST giữ source span, parser, DAG calculator, inline `{{...}}`, sửa cấu trúc bảo toàn nguồn, lưu trữ kép Plain UTF-8 / ZIP | Hoàn thành |
| **Phase 2** | Kết xuất vector thuần Rust (Toán LaTeX/Typst → SVG, `chart`/`plot`/`diagram` → SVG & PNG 300 DPI) | Hoàn thành |
| **Phase 3** | Ứng dụng văn phòng thuần `dw-ui` (Lipos): trình soạn thảo sống đa thẻ, lưới bảng tính + `fx`, mục lục, kéo-thả & Trình chiếu 16:9 | Hoàn thành |
| **Phase 4** | Smart Copy/Paste (Excel/Word) & Import/Export (`.pdf`, `.html`, `.docx`, `.xlsx`, `.pptx`) | Hoàn thành |
