# Antigravity Switcher v0.1.18

Phiên bản **v0.1.18** sửa triệt để 2 lỗi trên thanh Menu Bar macOS: ưu tiên hiển thị phần trăm hạn mức **Gemini** trên thanh bar và cập nhật menu Tray tại chỗ để không bị nháy/tắt khi bấm chuột phải.

---

## Điểm sửa lỗi nổi bật (v0.1.18)

* **Ưu tiên hiển thị hạn mức Gemini trên Menu Bar:** `quota_summary_from_rows` ưu tiên lấy mức thấp nhất trong pool **Gemini** (`5H` trước rồi đến `Tuần`), và chỉ fallback sang các model còn lại khi tài khoản không có dòng Gemini nào đang bật.
* **Sửa lỗi nháy/tắt menu Tray khi bấm chuột phải:** Gỡ thao tác dựng lại menu khi vừa bấm chuột phải và bổ sung cơ chế cập nhật từng mục menu tại chỗ (`LiveTrayMenu` qua `set_text` / `set_enabled` / `set_checked`) thay vì gọi `set_menu` lặp lại, giúp menu Tray mở ổn định ngay cả khi đếm ngược hoặc hạn mức đang tự động cập nhật.

---

## 📦 Tải về bản cài đặt (Download Installers)

* **macOS (Apple Silicon M1/M2/M3/M4):** `Antigravity Switcher_0.1.18_aarch64.dmg`
* **Windows (64-bit):** `Antigravity Switcher_0.1.18_x64-setup.exe`
