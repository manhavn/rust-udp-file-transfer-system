// App-local translations. Add new UI strings to both language dictionaries.
export const translations = {
  "en": {
    "language": "Language",
    "password_placeholder": "Only if required by the server",
    "desktop_subtitle": "Desktop client · Linux",
    "shortcut_choose": "select a file",
    "ready": "Ready",
    "not_configured_server": "Server not configured",
    "initial_hint": "Choose a file and enter the server address to get started.",
    "data_transfer": "Data transfer",
    "send_file": "Send file",
    "no_file": "No file selected",
    "select_any_file": "Choose any file on your computer",
    "path_here": "The file path will appear here",
    "choose_file": "Choose file",
    "background_upload": "Background upload",
    "background_description": "Background upload lets you keep using the app while a transfer runs.",
    "quick_send": "to send quickly.",
    "demo_title": "Create a test file",
    "demo_desc": "Test your server without an existing file",
    "demo_filename_label": "File name",
    "content": "Content",
    "demo_content": "Test content for a UDP demo file.",
    "create_demo": "Create and select demo file",
    "destination": "Destination",
    "server": "Server",
    "server_address": "Server address",
    "server_hint": "IPv4, IPv6, or resolvable hostname.",
    "password": "Password",
    "optional": "optional",
    "show_password": "Show",
    "hide_password": "Hide",
    "current_endpoint": "Current endpoint",
    "not_configured": "Not configured",
    "advanced": "Advanced settings",
    "advanced_desc": "Network ports and block size",
    "advanced_block_hint": "Default: 16 KiB. Change only if it matches the server configuration.",
    "reset_defaults": "Restore defaults",
    "autosave": "Settings are saved automatically on this device.",
    "recent_activity": "Recent activity",
    "history_title": "Transfer history",
    "clear_history": "Clear history",
    "history_empty": "No transfers yet",
    "history_empty_desc": "File transfer results will appear here.",
    "change_file": "Change file",
    "history_success": "Success",
    "history_error": "Failed",
    "history_done": "Completed",
    "history_failed": "Failed",
    "unknown_file": "Unknown file name",
    "unknown_time": "Unknown time",
    "reuse_file": "Reuse",
    "copy_hash": "Copy hash",
    "copied": "Copied",
    "copy_error_title": "Could not copy",
    "copy_error_desc": "Clipboard is unavailable.",
    "reuse_selected": "File selected again",
    "reuse_error": "Could not reuse file",
    "reuse_error_desc": "The file may have been moved or deleted.",
    "confirm_clear": "Clear all transfer history on this device?",
    "history_cleared": "History cleared",
    "history_cleared_desc": "Transfer history has been cleared from this device.",
    "choosing": "Selecting a file",
    "opening_picker": "Opening the file picker…",
    "cancelled": "File selection cancelled.",
    "selected": "File selected",
    "file_picker_error": "Could not select file",
    "missing_name": "File name required",
    "missing_name_desc": "Enter a name for the demo file.",
    "creating_demo": "Creating demo file",
    "creating_demo_desc": "Creating {file} in a temporary folder…",
    "demo_ready": "Demo file ready",
    "demo_error": "Could not create demo file",
    "defaults_restored": "Defaults restored",
    "no_file_title": "No file selected",
    "no_file_desc": "Select or create a file before sending.",
    "no_server_title": "No server configured",
    "no_server_desc": "Enter the receiving server address.",
    "invalid_port": "Invalid port",
    "invalid_port_desc": "UDP/HTTP ports must be between 1 and 65535.",
    "background_running": "Uploading in background",
    "background_running_desc": "{file} is being transferred. You can keep using the app.",
    "preparing_upload": "Preparing transfer",
    "calculating_hash": "Calculating SHA-256 for {file}…",
    "hash_error": "Hash calculation failed: {error}",
    "hash_title": "Could not calculate SHA-256",
    "uploading": "Uploading file",
    "background_prefix": "[Background] ",
    "status_success_code": "Completed (code 0)",
    "status_failure_code": "Error {code}: {description}",
    "bg_completed": "Background upload completed",
    "upload_completed": "File transfer completed",
    "upload_failed": "File transfer failed",
    "code_description": "Code {code}: {description}",
    "upload_crash": "Connection/native error: {error}",
    "upload_unfinished": "Could not finish transfer",
    "error_minus_1": "Invalid arguments",
    "error_minus_2": "File not found or unreadable",
    "error_minus_3": "SHA-256 calculation failed",
    "error_minus_4": "HTTP upload registration failed",
    "error_minus_5": "Unable to resolve IP/UDP address",
    "error_minus_6": "Unable to bind local UDP port",
    "error_minus_7": "UDP transfer failed or timed out",
    "error_minus_99": "Native FFI error",
    "error_unknown": "Unknown error code: {code}"
  },
  "vi": {
    "language": "Ngôn ngữ",
    "password_placeholder": "Chỉ nhập khi server yêu cầu",
    "desktop_subtitle": "Desktop client · Linux",
    "shortcut_choose": "chọn file",
    "ready": "Sẵn sàng",
    "not_configured_server": "Chưa cấu hình server",
    "initial_hint": "Chọn file cần gửi và nhập địa chỉ server để bắt đầu.",
    "data_transfer": "Truyền dữ liệu",
    "send_file": "Gửi file",
    "no_file": "Chưa chọn file",
    "select_any_file": "Chọn một file bất kỳ trên máy tính",
    "path_here": "Đường dẫn file sẽ hiển thị tại đây",
    "choose_file": "Chọn file",
    "background_upload": "Gửi nền",
    "background_description": "Gửi nền cho phép bạn tiếp tục thao tác trong ứng dụng trong khi tác vụ đang chạy.",
    "quick_send": "để gửi nhanh.",
    "demo_title": "Tạo file thử nghiệm",
    "demo_desc": "Dùng khi cần test nhanh server mà không có file sẵn",
    "demo_filename_label": "Tên file",
    "content": "Nội dung",
    "demo_content": "Nội dung thử nghiệm của file demo truyền tải UDP.",
    "create_demo": "Tạo và chọn file demo",
    "destination": "Đích nhận",
    "server": "Máy chủ",
    "server_address": "Địa chỉ server",
    "server_hint": "IPv4, IPv6 hoặc hostname có thể phân giải được.",
    "password": "Mật khẩu",
    "optional": "tùy chọn",
    "show_password": "Hiện",
    "hide_password": "Ẩn",
    "current_endpoint": "Endpoint hiện tại",
    "not_configured": "Chưa cấu hình",
    "advanced": "Cài đặt nâng cao",
    "advanced_desc": "Cổng mạng và kích thước block",
    "advanced_block_hint": "Mặc định 16 KiB. Chỉ đổi khi bạn biết cấu hình server phù hợp.",
    "reset_defaults": "Khôi phục mặc định",
    "autosave": "Cấu hình được tự động lưu trên máy này.",
    "recent_activity": "Hoạt động gần đây",
    "history_title": "Lịch sử truyền",
    "clear_history": "Xóa lịch sử",
    "history_empty": "Chưa có lượt truyền nào",
    "history_empty_desc": "Kết quả gửi file sẽ xuất hiện tại đây.",
    "change_file": "Đổi file",
    "history_success": "Thành công",
    "history_error": "Lỗi",
    "history_done": "Hoàn tất",
    "history_failed": "Thất bại",
    "unknown_file": "Không rõ tên file",
    "unknown_time": "Không rõ thời gian",
    "reuse_file": "Dùng lại",
    "copy_hash": "Copy hash",
    "copied": "Đã copy",
    "copy_error_title": "Không thể sao chép",
    "copy_error_desc": "Clipboard hiện không khả dụng.",
    "reuse_selected": "Đã chọn lại file",
    "reuse_error": "Không thể dùng lại file",
    "reuse_error_desc": "File có thể đã bị di chuyển hoặc xóa khỏi máy.",
    "confirm_clear": "Xóa toàn bộ lịch sử truyền file trên máy này?",
    "history_cleared": "Đã xóa lịch sử",
    "history_cleared_desc": "Lịch sử truyền file trên máy này đã được làm sạch.",
    "choosing": "Đang chọn file",
    "opening_picker": "Đang mở hộp thoại chọn file từ máy tính...",
    "cancelled": "Đã hủy chọn file.",
    "selected": "Đã chọn file",
    "file_picker_error": "Không thể chọn file",
    "missing_name": "Thiếu tên file",
    "missing_name_desc": "Nhập tên file demo trước khi tạo.",
    "creating_demo": "Đang tạo file demo",
    "creating_demo_desc": "Đang tạo {file} trong thư mục tạm...",
    "demo_ready": "File demo đã sẵn sàng",
    "demo_error": "Tạo file demo thất bại",
    "defaults_restored": "Đã khôi phục mặc định",
    "no_file_title": "Chưa có file",
    "no_file_desc": "Chọn hoặc tạo một file trước khi gửi.",
    "no_server_title": "Chưa có server",
    "no_server_desc": "Nhập địa chỉ server nhận file.",
    "invalid_port": "Cổng không hợp lệ",
    "invalid_port_desc": "UDP/HTTP port phải nằm trong khoảng 1–65535.",
    "background_running": "Đang gửi nền",
    "background_running_desc": "{file} đang được xử lý. Bạn có thể tiếp tục thao tác trong ứng dụng.",
    "preparing_upload": "Đang chuẩn bị truyền",
    "calculating_hash": "Đang tính SHA-256 cho {file}...",
    "hash_error": "Lỗi tính hash: {error}",
    "hash_title": "Không thể tính SHA-256",
    "uploading": "Đang truyền file",
    "background_prefix": "[Gửi nền] ",
    "status_success_code": "Hoàn tất (mã 0)",
    "status_failure_code": "Lỗi {code}: {description}",
    "bg_completed": "Gửi nền hoàn tất",
    "upload_completed": "Truyền file hoàn tất",
    "upload_failed": "Truyền file thất bại",
    "code_description": "Mã {code}: {description}",
    "upload_crash": "Lỗi kết nối/native: {error}",
    "upload_unfinished": "Không thể hoàn tất truyền file",
    "error_minus_1": "Tham số không hợp lệ",
    "error_minus_2": "Không tìm thấy hoặc không đọc được file",
    "error_minus_3": "Tính mã băm SHA-256 thất bại",
    "error_minus_4": "Đăng ký tải lên qua HTTP thất bại",
    "error_minus_5": "Không phân giải được địa chỉ IP/UDP",
    "error_minus_6": "Không thể bind cổng UDP cục bộ",
    "error_minus_7": "Truyền UDP thất bại hoặc hết thời gian chờ",
    "error_minus_99": "Native FFI gặp lỗi",
    "error_unknown": "Mã lỗi không xác định: {code}"
  }
};

const LOCALE_KEY = "app_language";
export let currentLanguage = localStorage.getItem(LOCALE_KEY) === "vi" ? "vi" : "en";

export function t(key, values = {}) {
  let message = translations[currentLanguage][key];
  if (message === undefined) {
    console.warn(`Missing ${currentLanguage} translation: ${key}`);
    return key;
  }
  return message.replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? ""));
}

/** Re-translate a complete UI message from the previous language where possible. */
export function translateKnown(message, previousLanguage) {
  const previous = translations[previousLanguage] ?? translations.en;
  const match = Object.keys(previous).find((key) => previous[key] === message);
  return match ? t(match) : message;
}

export function setLanguage(language) {
  currentLanguage = language === "vi" ? "vi" : "en";
  localStorage.setItem(LOCALE_KEY, currentLanguage);
  document.documentElement.lang = currentLanguage;
  document.querySelector(".locale-switch")?.setAttribute("aria-label", t("language"));
  document.querySelectorAll("[data-i18n]").forEach((element) => {
    element.textContent = t(element.dataset.i18n);
  });
  document.querySelectorAll("[data-i18n-placeholder]").forEach((element) => {
    element.placeholder = t(element.dataset.i18nPlaceholder);
  });
  document.querySelectorAll("[data-i18n-default]").forEach((element) => {
    const key = element.dataset.i18nDefault;
    const previous = translations[currentLanguage === "en" ? "vi" : "en"][key];
    if (!element.dataset.i18nInitialized || element.value === previous) element.value = t(key);
    element.dataset.i18nInitialized = "true";
  });
  document.querySelectorAll("[data-language]").forEach((button) => {
    const active = button.dataset.language === currentLanguage;
    button.classList.toggle("active", active);
    button.setAttribute("aria-pressed", String(active));
  });
}
