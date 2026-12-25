DEMEN — MACOS (APPLE SILICON & INTEL)
====================================

1. Cài đặt từ file .dmg:
   - Mở file `Demen-<version>-macos-<arch>.dmg` và kéo `Demen.app` vào thư mục `Applications`.
   - Mở thử `mau-bao-cao.demen` đi kèm để xem tài liệu hỗn hợp mẫu.

2. Dùng bản Portable (.zip):
   - Giải nén `Demen-Portable-<version>-macos-<arch>.zip` và chạy trực tiếp `Demen.app`.

3. Lưu ý Gatekeeper (khi app chưa công chứng Apple Developer):
   - Nếu macOS báo không xác minh được nhà phát triển, bấm chuột phải vào `Demen.app` -> **Open**
     hoặc chạy 1 lần trong Terminal:
       xattr -dr com.apple.quarantine Demen.app

4. Phím tắt nhanh trên macOS:
   - Cmd+O         : Mở tệp `.demen`
   - Cmd+S         : Lưu tài liệu
   - Cmd+F         : Tìm và thay thế
   - Cmd+Shift+P   : Chèn ảnh vào gói `.demen` (ZIP)
   - F5            : Trình chiếu Slide 16:9 toàn màn hình (mũi tên Trái/Phải chuyển slide, Esc thoát)

---
DEMEN — MACOS EDITION
- Drag `Demen.app` into `Applications` from the `.dmg`, or run directly from the portable `.zip`.
- If Gatekeeper warns on first launch, right-click -> Open or run: `xattr -dr com.apple.quarantine Demen.app`
- Source & Releases: https://github.com/dxsl-org/demen
