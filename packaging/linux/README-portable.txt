DEMEN — BẢN PORTABLE LINUX (x86_64)
===================================

1. Chạy ngay không cần cài đặt:
   chmod +x demen
   ./demen mau-bao-cao.demen

2. Chế độ Portable (`portable.flag`):
   - Có sẵn tệp `portable.flag` cạnh `demen`, nên lịch sử tệp gần đây được lưu
     vào `./data/recent.json` trong cùng thư mục (rất tiện chép sang USB/thư mục riêng).
   - Nếu muốn tích hợp vào menu ứng dụng + liên kết đuôi tệp `.demen` cho user hiện tại:
     chmod +x install-user.sh
     ./install-user.sh

3. Yêu cầu hệ thống Linux:
   - `fontconfig` (có sẵn trên hầu hết desktop Ubuntu/Fedora/Arch).
   - Hộp thoại mở/lưu tệp dùng `xdg-desktop-portal` (hoặc tự động fallback `zenity`).

4. Phím tắt nhanh:
   - Ctrl+O       : Mở tệp `.demen`
   - Ctrl+S       : Lưu tài liệu
   - Ctrl+F       : Tìm và thay thế
   - Ctrl+Shift+P : Chèn ảnh vào gói `.demen` (ZIP)
   - F5 / F11     : Trình chiếu Slide 16:9 toàn màn hình (mũi tên Trái/Phải chuyển slide, Esc thoát)

---
DEMEN — LINUX PORTABLE EDITION (x86_64)
- Run `./demen` directly without installation.
- Run `./install-user.sh` to install `~/.local/bin/demen`, desktop shortcut, and `.demen` MIME association.
- Source & Releases: https://github.com/dxsl-org/demen
