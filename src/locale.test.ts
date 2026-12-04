import { expect, test } from "vitest";
import { localizeHostMessage, readLocale, themeDescriptionKey, translate } from "./locale";

test("a missing language stays Vietnamese", () => {
  expect(readLocale(null)).toBe("vi");
  expect(readLocale("fr")).toBe("vi");
  expect(readLocale("en")).toBe("en");
});

test("english replaces placeholders and known host messages", () => {
  expect(translate("en", "delete_title", { email: "ada@example.com" })).toBe("Delete ada@example.com?");
  expect(translate("en", "connected_ide")).toBe("Connected to Antigravity IDE");
  expect(translate("vi", "connected_ide")).toBe("Đang kết nối Antigravity IDE");
  expect(translate("vi", "system_status")).toBe("Trạng thái hệ thống");
  expect(translate("en", "system_status")).toBe("System Status");
  expect(translate("vi", "current")).toBe("Hiện tại");
  expect(translate("en", "current")).toBe("Current");
  expect(translate("vi", "dashboard_title")).toBe("Bảng điều khiển tài khoản");
  expect(translate("en", "dashboard_title")).toBe("Account Dashboard");
  expect(translate("vi", "settings_general")).toBe("Chung & Hạn mức");
  expect(translate("en", "settings_general")).toBe("General & Quota");
  expect(translate("vi", "settings_appearance")).toBe("Giao diện & Theme");
  expect(translate("en", "settings_appearance")).toBe("Appearance & Theme");
  expect(translate("vi", "settings_about")).toBe("Cập nhật & App");
  expect(translate("en", "settings_about")).toBe("Updates & App");
  expect(translate("vi", "quota_window_default")).toBe("Khung giờ hạn mức mặc định");
  expect(translate("en", "quota_window_default")).toBe("Default quota window");
  expect(translate("vi", "recommended")).toBe("Khuyên dùng");
  expect(translate("en", "recommended")).toBe("Recommended");
  expect(translate("vi", "switch_to_this_account")).toBe("Chuyển sang tài khoản này");
  expect(translate("vi", "view_all_models", { count: "5" })).toBe("Xem tất cả (5)");
  expect(translate("en", "view_all_models", { count: "5" })).toBe("View all (5)");
  expect(translate("vi", "supported_models_title")).toBe("Model hỗ trợ");
  expect(translate("en", "supported_models_title")).toBe("Supported Models");
  expect(translate("vi", "no_active_account")).toBe("Chưa kết nối tài khoản nào");
  expect(translate("en", "no_active_account")).toBe("No active account connected");
  expect(translate("en", "safe_mode")).toBe("Safe Mode (Anti-Abuse Guard)");
  expect(translate("vi", "protected_badge")).toBe("Được bảo vệ");
  expect(translate("vi", "resets_in_short", { time: "2h 46m" })).toBe("Reset sau 2h 46m");
  expect(translate("en", "resets_in_short", { time: "5d 19h" })).toBe("Resets in 5d 19h");
  expect(
    localizeHostMessage(
      "en",
      "Vừa làm mới toàn bộ xong. Đợi 45s để tránh gửi yêu cầu quá dày.",
    ),
  ).toBe("Recently refreshed all accounts. Wait 45s to avoid excessive requests.");
  expect(localizeHostMessage("en", "Máy chưa cài Antigravity IDE.")).toBe("Antigravity IDE is not installed.");
  expect(localizeHostMessage("en", "Không thấy tài khoản sample-pro.")).toBe("Account sample-pro was not found.");
  expect(localizeHostMessage("vi", "Máy chưa cài Antigravity IDE.")).toBe("Máy chưa cài Antigravity IDE.");
  expect(localizeHostMessage("en", "unexpected detail")).toBe("unexpected detail");
});

test("theme descriptions follow the preset id", () => {
  expect(themeDescriptionKey("nord")).toBe("theme_nord");
  expect(themeDescriptionKey("missing")).toBe("theme_violet");
});
