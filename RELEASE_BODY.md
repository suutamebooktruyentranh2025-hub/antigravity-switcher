# Antigravity Switcher v0.1.16

Phiên bản **v0.1.16** đồng bộ hiển thị hạn mức **Gemini 4** & nhóm **Tuần** khớp Antigravity IDE, bổ sung cache Access Token + tự động làm mới khi mở app/Tray (chống trùng request), Telemetry trạng thái thực và chuyển nhanh tài khoản dự phòng khi cạn hạn mức.

---

## Điểm mới nổi bật (v0.1.16)

* **Đồng bộ Gemini 4 & Hạn mức Tuần như Antigravity IDE:** Dùng `antigravity/cli` User-Agent, lọc model nội bộ/ẩn, đọc động phiên bản `agy` từ `~/.gemini/bin/agy.version.json` và cache thông tin phiên bản bằng `OnceLock` để tránh spawn tiến trình lặp lại.
* **Cache Access Token & Refresh-on-Open an toàn:** Cache Access Token theo vòng đời (`expires_in`) để giảm gọi Google OAuth token endpoint; tự động làm mới tài khoản hiện tại khi mở cửa sổ hoặc mở menu Tray (TTL `60s`, chống spam & chống gọi trùng qua `ActiveRefreshGate`).
* **Khóa Mutex gọn nhẹ & Làm mới toàn bộ bền bỉ:** Tách Keychain/HTTP I/O ra khỏi `state.store.lock()`, đồng thời `Làm mới tất cả` tiếp tục chạy hết danh sách khi có tài khoản lỗi và hiển thị thông báo tổng hợp từng phần.
* **Telemetry thực & Chuyển nhanh tài khoản dự phòng:** Hiển thị trạng thái thực của Antigravity IDE (`Đang hoạt động` / `Đã đóng`) và tự động kiểm tra (`Đang tắt` / `Tạm dừng` / `Xm`), thêm đếm ngược reset trên thẻ dự phòng, đồng bộ 4 model ở chế độ danh sách và nút **chuyển nhanh sang tài khoản dự phòng tốt nhất** ngay trong banner cảnh báo `5H ≤ 5%`.

---

## 📦 Tải về bản cài đặt (Download Installers)

* **macOS (Apple Silicon M1/M2/M3/M4):** `Antigravity Switcher_0.1.16_aarch64.dmg`
* **Windows (64-bit):** `Antigravity Switcher_0.1.16_x64-setup.exe`
