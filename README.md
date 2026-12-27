# Demen

Ứng dụng văn phòng **100% offline, thuần Rust + [Lipos](https://github.com/dxsl-org/lipos)** xây dựng xoay quanh định dạng tài liệu sống **`.demen`** — hợp nhất **văn bản có định dạng**, **bảng tính công thức Excel**, **toán học LaTeX/Typst**, **biểu đồ**, **đồ thị hàm số**, **sơ đồ**, **trích dẫn & tài liệu tham khảo** và **slide trình chiếu 16:9** trong cùng một tệp duy nhất.

## Tính năng chính

- **Một tệp `.demen` chứa mọi dữ liệu hỗn hợp**:
  - **Văn bản & Biểu thức sống (`{{...}}`)**: nhúng trực tiếp kết quả công thức từ bảng tính và tham số vào đoạn văn, tiêu đề, slide; sửa 1 ô là toàn bộ tài liệu tự tính lại theo đồ thị phụ thuộc (DAG).
  - **Bảng tính công thức kiểu Excel (`sheet`)**: hiển thị dạng lưới căn lề chuẩn bảng (số căn phải, chữ căn trái), thanh công thức `fx` kèm điều hướng ô, menu chuột phải chèn/xóa dòng tại chỗ, định dạng cột 1 chạm (`VND`, `USD`, `%`, số nguyên, thập phân), hỗ trợ `SUM`, `AVERAGE`, `IF`, `ROUND`, `SUMIF`, `COUNTIF`, `NPV`, `IRR`, `PMT`, tham chiếu chéo liên bảng bảo toàn nguồn byte-for-byte.
  - **Toán học, Trực quan vector & Trích dẫn (`[@key]`)**: render trực tiếp LaTeX / Typst (`math`), biểu đồ (`chart`), đồ thị hàm số (`plot`), sơ đồ luồng/sequence/timeline (`diagram`) ra SVG sắc nét và PNG 300 DPI với bộ đệm render HiDPI 2.0x; hỗ trợ danh mục `references` tự động đánh số `[1]`, `[2]` đồng bộ trên UI và mọi định dạng xuất.
  - **Trình chiếu 16:9 (`:::slide`, `{.slide}`)**: chuyển đổi tức thời giữa **Tài liệu**, **Chia đôi**, **Mã nguồn** và **Trình chiếu 16:9 toàn màn hình** (`F5` / `F11`, điều hướng bàn phím) kèm ghi chú diễn giả.
  - **Chèn ảnh trực tiếp vào gói `.demen` ZIP**: hỗ trợ PNG, JPEG, WebP, SVG qua nút `+ Ảnh…` (`Ctrl+Shift+P`), kéo-thả hoặc dán từ clipboard; hỗ trợ hoàn tác/làm lại có nhận thức ảnh, tự dọn ảnh mồ côi khi lưu và nhúng ảnh đồng bộ khi xuất PDF/HTML/DOCX/PPTX.
  - **Giao diện Lipos 0.5.2 (`CELLOS` & `PAPER`)**: bảng lệnh nhanh **Command Palette** (`Ctrl+K` / `Cmd+K`), sửa khối trực tiếp tại chỗ kèm thanh định dạng nhanh, menu chuột phải (`ContextMenuArea`), mục lục cuộn thẳng tới khối, tìm & thay thế có bước nhảy kết quả, toast nổi tự tắt, cảnh báo chưa lưu khi đóng thẻ/thoát và lưu tùy chọn giao diện (`settings.json`).
- **Lưu trữ kép trên cùng đuôi `.demen`**:
  - **Mặc định (Tự động)**: tệp văn bản UTF-8 thuần (thân thiện Git/diff), tự động chuyển sang container ZIP nén chuẩn OCF khi dung lượng ≥ 512 KB hoặc có tài nguyên nhị phân; có thể chọn **Luôn lưu UTF-8 thuần** hoặc **Luôn nén ZIP**.
- **Tương thích ngược với Office**:
  - Kéo-thả hoặc **Nhập**: `.xlsx`, `.docx` (kèm ảnh nhúng), `.pptx` (kèm ảnh nhúng & ghi chú), `.csv`, `.tsv`.
  - **Xuất** (giữ nguyên định dạng Markdown đậm/nghiêng/danh sách/trích dẫn & ảnh nhúng): `.pdf` (Tài liệu A4 & Slide 16:9), `.html`, `.docx`, `.xlsx`, `.pptx`.
  - **Dán / Chép thông minh**: dán bảng Excel TSV / Word HTML / ảnh clipboard trực tiếp vào `.demen`, hoặc chép bảng tính sang Excel giữ nguyên công thức `=...`.

## Cấu trúc mã nguồn

- `crates/dw-doc` — lõi định dạng `.demen`: đặc tả AST giữ byte span, parser Markdown+, DAG calculator, trích dẫn & danh mục tham khảo, renderer SVG/PNG (Typst + resvg), projector slide 16:9, lưu trữ kép Plain/ZIP và interop Office.
- `crates/dw-ui` — ứng dụng desktop thuần Lipos 0.5.2 (multi-tab, bảo vệ chưa lưu, Undo/Redo theo tài nguyên, Command Palette, sửa khối tại chỗ, lưới bảng tính + `fx`, mục lục cuộn khối, slide projector, biểu tượng Win32/macOS/Linux).
- `docs/demen-format-spec.md` — [đặc tả định dạng `.demen` v1.0](docs/demen-format-spec.md).
- `.github/workflows/` — [CI đa nền tảng](.github/workflows/ci.yml) và [phát hành tự động 3 hệ điều hành](.github/workflows/release.yml).

## Tải xuống (Windows, Linux, macOS)

Tải sẵn từ [GitHub Releases](https://github.com/dxsl-org/demen/releases/latest):

- **Windows (`x86_64`)**:
  - **Bản cài đặt (`.exe`)**: `Demen-Setup-<version>-windows-x86_64.exe` — cài vào Start Menu, tùy chọn shortcut Desktop, biểu tượng ứng dụng tích hợp và tự động liên kết đuôi tệp `.demen`.
  - **Bản Portable (`.zip`)**: `Demen-Portable-<version>-windows-x86_64.zip` — giải nén và chạy `demen.exe` trực tiếp không cần cài đặt (lưu cấu hình tại `data\recent.json` & `data\settings.json`, kèm tệp mẫu `mau-bao-cao.demen`).
- **Linux (`x86_64`)**:
  - **Gói cài đặt (`.deb`)**: `Demen-<version>-linux-amd64.deb` — cài đặt `/usr/bin/demen`, biểu tượng desktop và MIME `.demen` cho Ubuntu/Debian.
  - **Bản Portable (`.tar.gz`)**: `Demen-Portable-<version>-linux-x86_64.tar.gz` — giải nén chạy ngay `./demen` (có sẵn `portable.flag` và script `./install-user.sh`).
- **macOS (`arm64` Apple Silicon & `x86_64` Intel)**:
  - **Bộ cài đặt (`.dmg`)**: `Demen-<version>-macos-<arch>.dmg` — kéo `Demen.app` (kèm biểu tượng `Demen.icns` & liên kết `.demen`, phím tắt `Cmd`) vào `Applications`.
  - **Bản Portable (`.zip`)**: `Demen-Portable-<version>-macos-<arch>.zip` — giải nén và mở `Demen.app`.

## Yêu cầu & Cách chạy từ mã nguồn

Yêu cầu: **Rust 1.99+** (edition 2024). Trên Linux cần thêm `pkg-config`, `libfontconfig1-dev`, `libxkbcommon-dev`.

```powershell
# Chạy ứng dụng desktop Demen
cargo run -p dw-ui --bin demen

# Mở trực tiếp một tệp .demen
cargo run -p dw-ui --bin demen -- path/to/tai-lieu.demen

# Đóng gói phát hành trên từng hệ điều hành
pwsh -NoProfile -ExecutionPolicy Bypass -File packaging/windows/build-release.ps1
bash packaging/linux/build-release.sh
bash packaging/macos/build-release.sh

# Kiểm tra lint và chạy toàn bộ test
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked --lib --tests
```

## Giấy phép

Phát hành song song theo **MIT License** hoặc **Apache License 2.0** ([LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)). Thông tin mã nguồn bên thứ ba (bao gồm MPL-2.0 và SIL OFL-1.1) xem tại [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
