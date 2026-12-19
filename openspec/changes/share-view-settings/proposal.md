## Why

Người dùng (2026-12-19) muốn chia sẻ **cách xem** một log với đồng nghiệp chứ không phải một dòng: "tôi đang ẩn mấy tag này, lọc ERROR của Payment, tìm `timeout && payment`, tô đỏ mấy rule này — anh dán vào là thấy như tôi". Hôm nay mỗi thứ phải dựng lại tay từng ô, còn Highlight Rule là thứ duy nhất copy được thành text (ADR-0030). Hướng này đã được ghi ở D14 của change `main-view-scope`; giờ Scope / Filter đã tách rõ nên đóng gói được thành một đoạn text dán vào chat.

## What Changes

- Thêm **View Settings Text**: một đoạn TOML ngắn, có số version, đọc được bằng mắt, gồm các phần Scope, Filter (kể cả Time Range), Search (chữ, Regex Switch, màu Phrase đã chọn), Highlight Rules (kèm tên Highlight Template để tham khảo) và cột đang ẩn. Không chứa dòng log, đường dẫn file, Device, lệnh, Log Format.
- **Chỗ copy/paste**: chuột phải vào vùng trống của bất kỳ Side Panel nào bên phải (Scope, Filter, Highlights, Columns) ra cùng một menu: "Copy <panel> as View Settings" (chỉ phần đó, không qua sheet), "Copy View Settings…" (sheet tick từng phần và xem trước đúng đoạn text sẽ vào clipboard) và "Paste View Settings…". Command Palette có các lệnh tương ứng (kể cả Copy Search, vì Search không có panel).
- **Paste View Settings…**: ⌘V trên Main View (không ở ô chữ) khi clipboard là View Settings Text, hoặc menu vùng trống của Side Panel / Command Palette. Luôn mở **sheet xem trước** liệt kê từng phần sẽ đổi, mỗi phần tick được và chọn Thay / Gộp; báo Log Format khác, cột không có, giá trị chưa thấy, dòng không đọc được. Áp dụng là **một bước Undo**.
- Highlight Template trùng tên: paste không bao giờ tạo hay sửa Template; danh sách thành của Log Space (●), trừ khi trùng hệt Template cùng tên của format thì theo Template đó.
- Paste không tự tạo Saved Scope; toast sau khi áp có "Save as Saved Scope…".
- **An toàn**: text dán vào chỉ là dữ liệu, đọc theo schema chặt; không key nào chạy lệnh, mở file, kết nối Device hay cài plugin; giới hạn độ lớn (64 KiB, số cột/giá trị/rule/độ dài chuỗi); regex biên dịch có giới hạn kích thước; ký tự điều khiển / bidi hiện dạng thoát trong sheet.
- **MCP**: tool đọc `get_view_settings` và `apply_view_settings`. Agent được áp thẳng lên Log Space, không chặn gì (không cần Allow control, Highlight Rules vào danh sách của Log Space chứ không vào Agent Tab); vẫn cùng schema, giới hạn, một bước Undo và toast như paste của người dùng; `dry_run` để xem trước.

## Capabilities

### New Capabilities
- `share-view-settings`: View Settings Text (nội dung, định dạng, version, giới hạn), Copy toàn bộ / một phần, Paste với nhận diện, xem trước, Thay/Gộp, báo bỏ qua, Undo, xử lý Highlight Template trùng tên và các luật an toàn.

### Modified Capabilities
- `mcp-server`: thêm hai tool `get_view_settings` và `apply_view_settings`; cả hai dùng được khi MCP Server bật, `apply_view_settings` là tool thứ hai (sau `run_command`) đổi được view nhưng không cần Allow control.

## Impact

- **Phụ thuộc**: phần Scope cần change `main-view-scope` (branch `claude/fervent-wu-977226`, chưa vào main). Làm trước thì phần `[scope]` bị bỏ khi copy và báo "not supported" khi paste; không đổi gì khác.
- `log_core`: module mới `view_settings` (model, ghi/đọc TOML, giới hạn, so sánh để xem trước) dùng lại `filter::ColumnFilter` và luật Value State (ADR-0024); dùng crate `toml` (đã có trong `log_nsh`, thêm vào `log_core`).
- `log_nsh`: menu vùng trống của các Side Panel, Command, sheet Copy và sheet Paste, áp dụng một bước Undo, ⌘V trên Main View; `hl_template` dùng lại `to_clipboard_text` / `from_clipboard_text` cho từng rule.
- `log_nsh/src/mcp`: hai tool mới.
- Tài liệu: ADR-0043 (bản nháp), CONTEXT.md thêm **View Settings Text**.
