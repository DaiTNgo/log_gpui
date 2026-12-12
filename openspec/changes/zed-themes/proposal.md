## Why

Màu của log_nsh hiện là các hằng số `u32` cố định trong `pal` (`crates/log_nsh/src/kit.rs`), dùng ở hơn 1.000 chỗ trong 35 file, nên app chỉ có đúng một bộ màu sáng và không đổi được. Zed có sẵn định dạng theme JSON công khai (schema `v0.2.0`) với khoảng 140 token ngữ nghĩa, cùng các theme có giấy phép MIT (One, Ayu, Gruvbox) và rất nhiều theme cộng đồng cùng định dạng. Đọc thẳng định dạng này thì người dùng có ngay nhiều theme sáng/tối và tự thêm theme mà không cần app tự thiết kế từng bộ màu.

## What Changes

- **Theme** (khái niệm mới): một bộ giá trị cho mọi color token của app, có tên và kiểu sáng/tối. App đọc theme từ file JSON theo định dạng theme của Zed.
- App có sẵn: **log_nsh Light** (đúng các màu hiện nay, là mặc định) và các theme gốc của Zed có giấy phép MIT: One Light/Dark, Ayu Light/Dark/Mirage, Gruvbox Light/Dark (cả Hard, Soft). File `LICENSES` đi kèm.
- Người dùng thêm theme bằng cách bỏ file `.json` định dạng Zed vào thư mục `themes/` trong thư mục cấu hình của log_nsh (ví dụ file tải từ extension Catppuccin của Zed). File hỏng hay sai định dạng bị bỏ qua và được báo, không làm app lỗi.
- Chọn theme trong Settings (trang mới **Appearance**) hoặc lệnh **"Theme: Select"** trong Command Palette, có xem trước khi di chuyển trong danh sách; áp dụng ngay, không cần khởi động lại, và giữ qua các lần mở app.
- Màu vẫn giữ nghĩa đã chốt: đỏ chỉ cho lỗi, vàng hổ phách chỉ cho cảnh báo, accent chỉ cho thứ bấm được hay đang chọn, INFO trung tính. Token cú pháp của Zed được map có chọn lọc để không phá nghĩa này (ví dụ Key không lấy màu `syntax.property` vốn thường là đỏ).
- Highlight Palette (Marker, Highlight Rule, Text Highlight) dùng tông sáng hay tối theo kiểu của theme đang dùng; log_core đã có sẵn hai tông này.
- Các bảng màu đang viết cứng ngoài `pal` (`RULE_COLORS` ở `filter_hl.rs`, `FIELD_BG`/`FIELD_FG` ở `log_format_ui.rs`, màu trong `commands/tab.rs`) được đưa vào token.

## Capabilities

### New Capabilities
- `app-theme`: Theme là gì, các theme có sẵn và theme của người dùng, cách đọc file theme định dạng Zed (cả khi thiếu key), cách map key của Zed sang token của app mà vẫn giữ nghĩa của màu, chọn và áp dụng theme, xem trước, ghi nhớ lựa chọn, theme hỏng hoặc biến mất.

### Modified Capabilities
- `settings`: thêm trang **Appearance** (đứng đầu cột trái) chứa cài đặt Theme.

## Impact

- `crates/log_nsh/src/kit.rs`: `pal` đổi từ hằng số sang token đọc lúc chạy; mọi chỗ dùng `pal::X` (khoảng 1.037 chỗ, 35 file) đổi theo một mẫu cơ học.
- `crates/log_core`: module mới đọc và map theme định dạng Zed (thuần logic, có test), cùng các file theme đi kèm và `LICENSES`.
- `crates/log_nsh/src/prefs.rs`, `settings.rs`, `palette_ui.rs`/Command Palette: cài đặt Theme, trang Appearance, lệnh "Theme: Select".
- `ansi.rs`, `filter_hl.rs`, `log_format_ui.rs`, Value Colors, mọi bộ nhớ đệm có màu đã tính sẵn: phải tính lại khi đổi theme.
- Không thêm dependency mới (`serde_json` đã có). Không dùng code của Zed (GPL); chỉ dùng file JSON theme có giấy phép MIT.
