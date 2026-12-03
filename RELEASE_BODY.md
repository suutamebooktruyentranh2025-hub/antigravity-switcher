# Antigravity Switcher v0.1.13

Phiên bản **v0.1.13** khắc phục lỗi không tự mở lại **Antigravity IDE** sau khi đổi tài khoản và chỉ mở lại đúng Antigravity IDE khi ứng dụng này được cài trên máy.

---

## Sửa lỗi tự động mở lại Antigravity IDE

* **Làm sạch biến môi trường khi khởi chạy (`clean_open_command`):** Xóa các biến kế thừa từ môi trường IDE/Electron (`ELECTRON_*` gồm `ELECTRON_RUN_AS_NODE`, `VSCODE_*`, `ANTIGRAVITY_*`, `JETSKI_*`, `AGY_*`) trước khi gọi `open`, khắc phục lỗi Antigravity IDE tự thoát ngay sau ~130ms với mã thoát `0` khi Switcher từng được mở từ tiến trình của IDE.
* **Chỉ mở lại Antigravity IDE:** Khi `Antigravity IDE.app` tồn tại, quá trình chuyển tài khoản và nút mở lại thủ công chỉ khởi chạy **Antigravity IDE** (không mở kèm `Antigravity.app`, đồng thời vẫn đóng sạch các tiến trình đang chạy trước khi ghi phiên).
* **Kiểm tra ổn định sau khi mở (`LAUNCH_STABILITY_WAIT`):** Xác nhận tiến trình Antigravity IDE vẫn còn chạy ổn định sau khi launch để báo lỗi chính xác thay vì báo thành công giả nếu ứng dụng thoát sớm.

---

## 📦 Tải về bản cài đặt (Download Installers)

* **macOS (Apple Silicon M1/M2/M3/M4):** `Antigravity Switcher_0.1.13_aarch64.dmg`
* **Windows (64-bit):** `Antigravity Switcher_0.1.13_x64-setup.exe`
