## ADDED Requirements

### Requirement: get_view_settings trả View Settings Text của một Log Space
Tool `get_view_settings` SHALL dùng được khi MCP Server bật. Nó SHALL nhận `space` (id, bỏ trống là Log Space của tab đang hiện) và `parts` (bỏ trống là mọi phần không rỗng), và SHALL trả View Settings Text đúng như Copy View Settings sẽ chép với các phần đó, cùng dữ liệu ấy dạng JSON. Tool SHALL NOT đổi clipboard hay bất kỳ thứ gì người dùng đang xem. Log Space không tồn tại SHALL trả lỗi tool.

#### Scenario: Đọc cách xem
- **WHEN** Log Space "api-prod" có Filter hiện LEVEL `E` và Search `timeout`, và agent gọi `get_view_settings` với `space` của nó
- **THEN** kết quả có text với `LEVEL.show = ["E"]` và `text = "timeout"`, clipboard không đổi

### Requirement: apply_view_settings áp View Settings Text lên Log Space
Tool `apply_view_settings` SHALL dùng được khi MCP Server bật, không cần Allow control. Nó SHALL nhận `space`, `text`, `parts` (bỏ trống là mọi phần có trong text), `mode` cho từng phần (replace hoặc add, mặc định như sheet Paste) và `dry_run`. Nó SHALL đọc text với cùng schema, làm sạch và giới hạn như Paste View Settings. Với `dry_run`, nó SHALL trả những gì sẽ đổi, bị bỏ qua và không hiểu, và SHALL NOT đổi gì. Không có `dry_run`, nó SHALL áp mọi phần thẳng lên Log Space đã nêu, kể cả Highlight Rules vào danh sách của chính Log Space đó (không vào Agent Tab), như một bước Undo duy nhất, SHALL hiện toast "An agent applied view settings" có Undo, và trả cùng báo cáo. Như paste của người dùng, nó SHALL NOT tạo hay sửa Highlight Template và SHALL NOT lưu Saved Scope.

#### Scenario: Thử trước
- **WHEN** agent gọi `apply_view_settings` với `dry_run` true và text có `PID.hide = ["1"]` trên Log Space không có cột PID
- **THEN** kết quả liệt kê cột PID bị bỏ qua và view không đổi

#### Scenario: Áp khi Allow control tắt
- **WHEN** Allow control tắt và agent gọi `apply_view_settings` với text có `LEVEL.show = ["E"]` trong `[filter]` và `rules = ["red timeout"]`
- **THEN** Filter của Log Space hiện LEVEL `E`, rule `red timeout` có trong mục Highlights của Log Space, và toast "An agent applied view settings" hiện

#### Scenario: Người dùng hoàn tác
- **WHEN** agent áp text có Filter rồi người dùng bấm Undo trên toast
- **THEN** Filter trở lại như trước khi agent áp

## MODIFIED Requirements

### Requirement: Hai mức quyền
Khi MCP Server bật, các tool `get_state`, `read_rows`, `search_rows`, `list_commands`, `app_logs`, `get_view_settings` và `apply_view_settings` SHALL dùng được. Tool `run_command` SHALL chỉ chạy khi cài đặt Allow control cũng bật; khi nó tắt, `run_command` SHALL trả lỗi nói cần bật Allow control và SHALL NOT chạy gì. Tắt Allow control SHALL có hiệu lực với lời gọi kế tiếp. Các tool ngoài `run_command` và `apply_view_settings` SHALL NOT đổi tab, lựa chọn, Search, Filter, vị trí cuộn hay bất kỳ thứ gì người dùng đang xem.

#### Scenario: Chỉ đọc
- **WHEN** MCP Server bật, Allow control tắt, và agent gọi `run_command` với `id` "workspace.close_all_tabs"
- **THEN** tool trả lỗi "Allow control is off" và mọi tab vẫn mở

#### Scenario: Đọc không đổi màn hình
- **WHEN** người dùng đang gõ Search "timeout" ở Log Space "api-prod" và agent gọi `search_rows` với `query` "panic"
- **THEN** ô Search vẫn là "timeout", Matches và hàng đang chọn không đổi
