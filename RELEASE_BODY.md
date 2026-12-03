# Antigravity Switcher v0.1.12

Phiên bản **v0.1.12** khắc phục triệt để lỗi chuyển tài khoản bị văng ra trang đăng nhập trên Antigravity 2.37+, sửa lỗi mất hạn mức ở một số tài khoản, và đảm bảo khối Telemetry / nút thêm tài khoản luôn hiển thị.

---

## Sửa lỗi chuyển tài khoản & đồng bộ phiên đăng nhập

* **Bổ sung scope `https://www.googleapis.com/auth/aicode`:** Mọi lượt đăng nhập hoặc thêm tài khoản mới qua Google OAuth đều được cấp đủ quyền AICode theo yêu cầu của Antigravity 2.37+.
* **Ngăn tự động đăng xuất lặp lại trên token cũ:** Đánh dấu `aicode_scope_sign_out_attempted_at` trong payload phiên standalone để Antigravity giữ phiên ổn định (fallback CCPA) thay vì xóa `token: null` và bật trình duyệt đăng nhập lại mỗi lần chuyển.
* **Tự động đồng bộ token khi đăng nhập lại trong IDE:** Khi `refresh_token` đang chạy trong Antigravity thay đổi nhưng khớp email tài khoản đã lưu, Switcher tự nhận diện tài khoản hiện hành, cập nhật token mới vào Keychain vault và xóa cảnh báo hết phiên.

## Sửa lỗi hạn mức & giao diện Bento Hero

* **Đọc đủ bucket `100%` và fallback `quotaInfo`:** Giữ các pool `100%` không có trường `resetTime` từ `retrieveUserQuotaSummary` (hiển thị trạng thái *Sẵn sàng*), đồng thời fallback sang `quotaInfo` của `fetchAvailableModels` khi summary thiếu nhóm model (như *Gemini Models*).
* **Luôn hiển thị Telemetry & nút `+ Thêm tài khoản`:** Giữ hiển thị `bento-hero-grid` và thẻ *TELEMETRY* ngay cả khi chưa nhận diện được tài khoản đang dùng, kèm thẻ trạng thái trống hướng dẫn chọn hoặc thêm tài khoản.

---

## 📦 Tải về bản cài đặt (Download Installers)

* **macOS (Apple Silicon M1/M2/M3/M4):** `Antigravity Switcher_0.1.12_aarch64.dmg`
* **Windows (64-bit):** `Antigravity Switcher_0.1.12_x64-setup.exe`
