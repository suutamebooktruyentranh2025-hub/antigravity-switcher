# Antigravity Switcher v0.1.15

Phiên bản **v0.1.15** đồng bộ hoàn chỉnh chiều cao (`38px`) và giao diện đồng nhất theo theme cho dropdown sắp xếp trên thanh toolbar, tiếp nối các nâng cấp toàn diện từ **v0.1.14**.

---

## Cải thiện giao diện Toolbar (v0.1.15)

* **Đồng bộ chiều cao & giao diện Dropdown Sắp xếp:** Gỡ khung `<select>` mặc định của macOS, đồng bộ chiều cao `38px`, bo góc `12px` và icon mũi tên SVG theo màu theme cho toàn bộ control trên toolbar (ô tìm kiếm, `5H/Tuần`, bộ lọc gói, sắp xếp và chuyển dạng lưới/danh sách).

## Tổng hợp nâng cấp chính (từ v0.1.14)

* **UX & Menu Tray thông minh:** Hiển thị `%` hạn mức thấp nhất (`5H`/`W`) trên thanh menu macOS và tooltip, hỗ trợ gắn nhãn & tìm theo nhãn, sắp xếp danh sách, nút **Làm mới hạn mức** ngay trong Tray và thông báo lỗi chi tiết khi chuyển từ Tray thất bại.
* **Chế độ An toàn (Safe Mode):** Cooldown `60s` + giãn nhịp `1.2s/acc` cho *Làm mới tất cả*, cờ bảo vệ tài khoản chính / Chủ Family, cảnh báo đổi liên tiếp `< 15 phút` và thẻ lưu ý ToS.
* **Độ ổn định, Phím tắt & Windows:** Đánh thức scheduler tức thì (`Condvar`), tách gọn component UI, Launch at Login, phím tắt (`⌘F`, `⌘,`, `⌘R`, `Esc`) và hoàn thiện nhánh Windows (DPAPI vault, `tasklist`/`taskkill`, `state.vscdb`).

---

## 📦 Tải về bản cài đặt (Download Installers)

* **macOS (Apple Silicon M1/M2/M3/M4):** `Antigravity Switcher_0.1.15_aarch64.dmg`
* **Windows (64-bit):** `Antigravity Switcher_0.1.15_x64-setup.exe`
