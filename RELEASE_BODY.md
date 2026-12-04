# Antigravity Switcher v0.1.14

Phiên bản **v0.1.14** bổ sung Menu Tray thông minh, nhãn & bảo vệ tài khoản, **Chế độ An toàn (Safe Mode)** chống quét hạn mức, đánh thức scheduler tức thì, phím tắt nhanh, tự khởi động cùng hệ thống và hoàn thiện nhánh Windows.

---

## UX & Menu Tray thông minh

* **Menu bar & Tray:** Hiển thị `%` hạn mức thấp nhất (`5H` / `W`) ngay trên thanh menu macOS và tooltip; từng mục tài khoản hiển thị `[Nhãn] email (5H: %)`. Bổ sung nút **Làm mới hạn mức** ngay trong Tray và gửi thông báo chi tiết nếu chuyển từ Tray thất bại.
* **Nhãn tài khoản & Sắp xếp:** Gắn nhãn tùy biến hoặc chọn nhanh (*Cá nhân*, *Công việc*, *Family*, *Dự phòng*), tìm kiếm theo cả email lẫn nhãn, và sắp xếp danh sách theo *Mặc định*, *Hạn mức cao → thấp* hoặc *Reset sớm nhất*.

## Chế độ An toàn (Safe Mode)

* **Giãn nhịp `Làm mới tất cả`:** Khi bật Safe Mode (mặc định bật), áp dụng cooldown `60s` giữa các lượt làm mới toàn bộ và nghỉ `1.2s` giữa từng tài khoản để tránh burst request.
* **Bảo vệ tài khoản & Cảnh báo đổi nhanh:** Hỗ trợ cờ **Được bảo vệ** cho tài khoản chính / Chủ Family (hỏi xác nhận khi chuyển vào hoặc rời khỏi), cảnh báo khi đổi tài khoản liên tiếp trong vòng `< 15 phút`, kèm thẻ lưu ý Điều khoản Dịch vụ & nút mở nhanh Google Account Permissions.

## Độ ổn định, Tiện ích hệ thống & Windows

* **Đánh thức Scheduler tức thì (`Condvar`):** Thay đổi chu kỳ kiểm tra (`10–120 phút`) hoặc bật/tắt tự động kiểm tra có hiệu lực ngay lập tức.
* **Khởi động cùng hệ thống & Phím tắt:** Hỗ trợ Launch at Login (macOS `LaunchAgent` plist / Windows `HKCU\...\Run`) và phím tắt `⌘F` (Tìm), `⌘,` (Cài đặt), `⌘R` (Làm mới tài khoản hiện tại), `Esc` (Đóng hộp thoại).
* **Hoàn thiện nhánh Windows & Refactor UI:** Bổ sung DPAPI token vault, quản lý tiến trình Windows (`tasklist` / `taskkill`) kèm `state.vscdb`, và tách gọn `App.tsx` thành 8 component độc lập.

---

## 📦 Tải về bản cài đặt (Download Installers)

* **macOS (Apple Silicon M1/M2/M3/M4):** `Antigravity Switcher_0.1.14_aarch64.dmg`
* **Windows (64-bit):** `Antigravity Switcher_0.1.14_x64-setup.exe`
