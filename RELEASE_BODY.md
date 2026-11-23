# Antigravity Switcher v0.1.10

Phiên bản **v0.1.10** giữ refresh token khỏi dòng lệnh khi ghi Keychain và nhận tài khoản đang đăng nhập bằng fingerprint.

---

## Keychain

* Khi lưu hoặc khôi phục phiên, mật khẩu đi qua stdin của `security`. Danh sách tiến trình không còn thấy refresh token.
* Antigravity vẫn đọc được mục Keychain của phiên đang dùng.

## Nhận tài khoản đang đăng nhập

* Switcher lưu fingerprint của token trên từng tài khoản.
* Vòng kiểm tra mỗi 15 giây so fingerprint, không đọc lại token của mọi tài khoản.
* Tài khoản cũ được đọc Keychain một lần để tạo fingerprint.

---

## 📦 Tải về bản cài đặt (Download Installers)

* **macOS (Apple Silicon M1/M2/M3/M4):** `Antigravity Switcher_0.1.10_aarch64.dmg`
* **Windows (64-bit):** `Antigravity Switcher_0.1.10_x64-setup.exe`
