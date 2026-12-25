# Demen `v0.0.1`

Ứng dụng văn phòng **100% offline, thuần Rust + [Lipos](vendor/lipos)** xây dựng xoay quanh định dạng tài liệu sống **`.demen`** — hợp nhất **văn bản có định dạng**, **bảng tính công thức Excel**, **toán học LaTeX/Typst**, **biểu đồ**, **đồ thị hàm số**, **sơ đồ** và **slide trình chiếu 16:9** trong cùng một tệp duy nhất.

## Tính năng chính

- **Một tệp `.demen` chứa mọi dữ liệu hỗn hợp**:
  - **Văn bản & Biểu thức sống (`{{...}}`)**: nhúng trực tiếp kết quả công thức từ bảng tính và tham số vào đoạn văn, tiêu đề, slide; sửa 1 ô là toàn bộ tài liệu tự tính lại theo đồ thị phụ thuộc (DAG).
  - **Bảng tính công thức kiểu Excel (`sheet`)**: hiển thị dạng lưới tương tác (`A, B, C...` / dòng `1, 2, 3...`), thanh công thức `fx`, hỗ trợ `SUM`, `AVERAGE`, `IF`, `ROUND`, `SUMIF`, `COUNTIF`, `NPV`, `IRR`, `PMT`, tham chiếu chéo liên bảng và thêm/xóa dòng·cột bảo toàn nguồn byte-for-byte.
  - **Toán học & Trực quan vector thuần Rust**: render trực tiếp LaTeX / Typst (`math`), biểu đồ (`chart`), đồ thị hàm số (`plot`), sơ đồ luồng/sequence/timeline (`diagram`) ra SVG sắc nét và PNG 300 DPI.
  - **Trình chiếu 16:9 (`:::slide`, `{.slide}`)**: chuyển đổi tức thời giữa chế độ **Tài liệu**, **Chia đôi**, **Mã nguồn** và **Trình chiếu 16:9** kèm ghi chú diễn giả.
- **Lưu trữ kép trên cùng đuôi `.demen`**:
  - **Mặc định (Tự động)**: tệp văn bản UTF-8 thuần (thân thiện Git/diff), tự động chuyển sang container ZIP nén chuẩn OCF khi dung lượng ≥ 512 KB hoặc có tài nguyên nhị phân; có thể chọn **Luôn lưu UTF-8 thuần** hoặc **Luôn nén ZIP**.
- **Tương thích ngược với Office**:
  - Kéo-thả hoặc **Nhập**: `.xlsx`, `.docx`, `.pptx`, `.csv`, `.tsv`.
  - **Xuất**: `.pdf` (Tài liệu A4 & Slide 16:9), `.html`, `.docx`, `.xlsx`, `.pptx`.
  - **Dán / Chép thông minh**: dán bảng Excel TSV / Word HTML trực tiếp thành khối `.demen`, hoặc chép bảng tính sang Excel giữ nguyên công thức `=...`.

## Cấu trúc mã nguồn

- `crates/dw-doc` — lõi định dạng `.demen`: đặc tả AST giữ byte span, parser Markdown+, DAG calculator, renderer SVG/PNG (Typst + resvg), projector slide 16:9, lưu trữ kép Plain/ZIP và interop Office.
- `crates/dw-ui` — ứng dụng desktop thuần Lipos (multi-tab, Undo/Redo, MenuBar, lưới bảng tính, formula bar, mục lục, slide projector, kéo-thả tệp).
- `docs/demen-format-spec.md` — [đặc tả định dạng `.demen` v1.0](docs/demen-format-spec.md).

## Yêu cầu & Cách chạy

Yêu cầu: **Rust 1.99+** (edition 2024).

```powershell
# Chạy ứng dụng desktop Demen
cargo run -p dw-ui --bin demen

# Mở trực tiếp một tệp .demen
cargo run -p dw-ui --bin demen -- path\to\tai-lieu.demen

# Kiểm tra lint và chạy toàn bộ test
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --lib --tests
```
