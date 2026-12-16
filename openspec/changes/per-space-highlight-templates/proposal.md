## Why

Highlight Rule đang thuộc Project: mọi Log Space dùng chung một danh sách. Khi một Project có Log Space của nhiều Log Format (logcat và nginx), danh sách trộn rule của cả hai, phần lớn hiện mờ ở mỗi space; còn hai space cùng format thì không thể đọc bằng hai bộ rule khác nhau. Người dùng muốn cùng format thì dùng lại được, khác format thì không lẫn, và cùng format vẫn tách được bộ riêng. Filter ngược lại đang được giữ qua lần khởi động dù nó là câu hỏi của một lần điều tra (ADR-0030).

## What Changes

- **BREAKING (dữ liệu)**: Highlight Rule chuyển từ Project sang từng Log Space, vẫn được lưu qua lần khởi động.
- Thêm **Highlight Template**: danh sách rule có tên, giữ dưới một Log Format (hoặc Auto-detect), chung cho cả app. Log Space theo một Template (★ của format khi mở) cho tới khi bị sửa khỏi nó: thêm, xoá, sửa điều kiện, đổi màu, đổi thứ tự chép danh sách vào Log Space (dấu ●). Bật/tắt rule là của Log Space và không làm sửa khỏi Template; Template không có bật/tắt.
- Mục Highlights có nút chọn Template; khi ● có "Về lại mẫu", "Lưu vào mẫu" (đổi mọi Log Space đang theo, Undo được), "Lưu thành mẫu mới". Danh sách ● trở lại giống hệt Template (không tính bật/tắt) thì tự theo Template lại.
- Template đổi sau khi Log Space đã ●: mục Highlights báo, có "Xem khác biệt" để lấy từng rule, "Lấy bản mẫu", "Bỏ qua" (giữ qua khởi động tới lần đổi sau).
- Template chọn theo format Log Space đang đọc: Log Space's Log Format, hoặc File's Own Log Format với Log Space một file. Source File Shown Alone dùng danh sách của Log Space. Đổi format: đang theo Template thì chuyển sang ★ của format mới (không có ★ thì danh sách trống), đang ● thì giữ.
- Settings ▸ Log Formats: mỗi format (và Auto-detect) liệt kê Template của nó; đổi tên, xoá (Undo được; Log Space đang theo giữ rule thành của riêng), đặt hoặc bỏ ★. Rule của Template chỉ đổi từ một Log Space.
- Copy/paste Highlight Rule giữa các Log Space dạng chữ, mỗi rule một dòng; paste mặc định thêm vào cuối, có "Paste thay thế toàn bộ".
- Agent Tab có Highlight Rule riêng, lúc mở như Log Space của người dùng; "Apply to my view" chép cả Highlight. Agent SHALL NOT sửa Template.
- **BREAKING (hành vi)**: Filter và Time Range của Log Space và File View không còn được lưu qua lần khởi động; trong lúc app chạy vẫn giữ, kể cả khi đóng tab.
- Dữ liệu cũ: mỗi Log Space nhận bản riêng của danh sách Project; Project có rule mà không có Log Space thì danh sách thành Template dưới Auto-detect, đặt tên theo Project.
- Text Highlight vẫn thuộc Project; Value Color không đổi.

## Capabilities

### New Capabilities
- `highlight-template`: Highlight Template theo Log Format; theo và ● của Log Space; Về lại, Lưu vào, Lưu thành mẫu mới; báo khi Template đổi và Xem khác biệt; ★ mặc định; quản lý trong Settings; chuyển dữ liệu cũ.

### Modified Capabilities
- `highlight-rule`: rule thuộc Log Space thay cho Project; bật/tắt là của Log Space; copy/paste; Highlight Rule của Agent Tab.
- `log-filter`: Filter và Time Range không lưu qua lần khởi động, chỉ giữ trong lúc app chạy.
- `log-space-persistence`: danh sách thứ được lưu bỏ Filter, Highlights đổi thành Highlight Rule và Template đang theo của Log Space.
- `focus-group`: kịch bản "Filter vẫn được nhớ" đổi thành Filter không còn sau khi mở lại app.
- `settings`: trang Log Formats có phần Highlight Template cho mỗi format và mục Auto-detect.

## Impact

- `log_nsh/src/saved.rs`: `SpacesFile.rules` thành Highlight của từng `SpaceEntry`; `ViewState` thôi ghi Filter và Time Range; `spaces.json` lên bản 2 với bước chuyển dữ liệu.
- `log_nsh`: module mới cho Template và logic thuần (`hl_template.rs`), kho `highlight_templates.json` cạnh `log_formats.json` (`formats.rs`), `filter_hl.rs` (`w.fh.rules` thành danh sách hiệu lực của tab đang hiện), `right_dock.rs` (mục Highlights, picker, dòng báo, Xem khác biệt), `view_cmds.rs`, trang Log Formats của Settings, clipboard.
- `log_core::workspace` (mô hình của log_gpui) không đổi.
- MCP: `get_state` `highlight_rules` theo Log Space và Agent Tab, thêm Template chỉ đọc; `highlight.add_rule`/`edit_rule`/`remove_rule` sửa danh sách của tab đích, không bao giờ sửa Template (`mcp/state.rs`, `mcp/NOTES.md`).
- Change đang mở `agent-group-mcp`: requirement "Apply to my view" và "Agent Tab là view riêng" cần thêm Highlight Rule; change này ghi yêu cầu đó trong `highlight-rule`.
- Tài liệu: ADR-0030; `CONTEXT.md` (Highlight Template, Highlight Rule, Log Space, Filter, Agent Tab) đã cập nhật.
