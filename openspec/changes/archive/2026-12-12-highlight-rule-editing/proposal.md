## Why

Một Highlight Rule hiện chỉ bật tắt hoặc xoá được: muốn đổi màu hay sửa điều kiện phải xoá rồi gõ lại. Spec `highlight-rule` đã quy định rule đứng trên thắng, kéo để đổi thứ tự, đổi màu bằng ô màu và rule thuộc về Project, nhưng `log_nsh` chưa làm đủ; spec còn mô tả form chọn cột của bản cũ và một số đếm mà người dùng không cần.

## What Changes

- **Sửa điều kiện tại chỗ**: double click chữ của một rule để sửa; Enter nhận, Esc huỷ.
- **Đổi màu tại chỗ**: bấm ô màu của rule mở các màu để chọn.
- **Thứ tự ưu tiên**: khi một hàng khớp nhiều rule, rule đứng trên thắng; kéo hàng để đổi thứ tự (làm cho `log_nsh` khớp spec có sẵn).
- **Rule thuộc về Project**: dùng chung cho mọi Log Space của Project, lưu qua lần mở lại (làm cho `log_nsh` khớp spec có sẵn).
- **Bỏ số hàng khớp** cạnh mỗi rule. **BREAKING**
- Spec của mục Highlights được viết lại theo ô "New rule" gõ điều kiện của `log_nsh` (`LEVEL = ERROR` hoặc một Search Expression), thay cho form chọn cột.

**Ngoài phạm vi:**
- Text Highlight (tạo bằng phím H, danh sách và nút xoá của nó).
- Highlight Palette và bộ màu.
- Tạo rule từ menu chuột phải (đã bỏ ở `line-and-text-menus`).

## Capabilities

### New Capabilities

(không có)

### Modified Capabilities

- `highlight-rule`: requirement "Mục Highlights" viết lại (ô New rule gõ điều kiện, sửa tại chỗ, không có số đếm).

## Impact

- `crates/log_nsh/src/right_dock.rs`: hàng rule (ô màu bấm được, sửa tại chỗ, kéo đổi thứ tự).
- `crates/log_nsh/src/filter_hl.rs`: `rules` (đổi thứ tự, sửa, đổi màu), `paint` theo thứ tự ưu tiên, nơi lưu rule theo Project.
- `crates/log_nsh/tests/filter_highlights.rs`.
- `CONTEXT.md`: Highlight Rule (thuộc Project, sửa được, thứ tự ưu tiên).
