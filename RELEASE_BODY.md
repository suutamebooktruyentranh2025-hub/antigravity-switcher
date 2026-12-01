# Antigravity Switcher v0.1.11

Phiên bản **v0.1.11** nâng cấp cơ chế nhận diện model động từ Cloud Code API, phân tách rõ ràng các model theo Quota Pool, xử lý chuẩn các model yêu cầu gói trả phí (Paid Pro / Ultra) và khắc phục trạng thái xoay của nút làm mới.

---

## Nhận diện Model động & Quota Pool

* **Loại bỏ danh sách model hardcode cũ:** Tự động đọc danh mục model khả dụng từ `fetchAvailableModels` (`agentModelSorts`, `groupedModels`, `models`) kết hợp dữ liệu từ `loadCodeAssist` (`cloudaicompanionProject`) và `retrieveUserQuotaSummary`.
* **Gom nhóm thông minh & lọc model bị khóa:** Tự động gộp các biến thể thinking (`Low` / `Medium` / `High`), bỏ qua placeholder nội bộ, và tách riêng các model có `disabled: true` (*Paid Pro / Ultra*) khỏi thanh hạn mức hoạt động & cảnh báo sắp hết quota.
* **Dự phòng khi `retrieveUserQuotaSummary` lỗi (403):** Fallback tự động sang `quotaInfo` trong `fetchAvailableModels` và xử lý chuẩn giá trị `0%` bị lược bỏ trong Protobuf JSON.
* **Hộp thoại Model hỗ trợ:** Bổ sung nút **Xem tất cả** / `+N model khác` mở dialog liệt kê đầy đủ model theo từng Quota Pool dùng chung (`Gemini`, `Claude & GPT`) và mục riêng cho model yêu cầu nâng cấp gói.

## Sửa lỗi nút Làm mới & Phản hồi UI

* **Hiệu ứng xoay nút làm mới:** Giữ icon làm mới trực tiếp bên trong `.refresh-btn` để `.is-loading svg` xoay rõ nét trên nền accent, tách riêng trạng thái làm mới thủ công (`manual_refreshing_id`) và tự động (`auto_refreshing_id`) để scheduler nền không ngắt animation giữa chừng.
* **Bảo mật Keychain & Nhận diện phiên:** Ghi refresh token qua stdin của `security`, nhận diện tài khoản đang đăng nhập bằng fingerprint và giữ UI mượt mà khi chuyển/làm mới.

---

## 📦 Tải về bản cài đặt (Download Installers)

* **macOS (Apple Silicon M1/M2/M3/M4):** `Antigravity Switcher_0.1.11_aarch64.dmg`
* **Windows (64-bit):** `Antigravity Switcher_0.1.11_x64-setup.exe`
