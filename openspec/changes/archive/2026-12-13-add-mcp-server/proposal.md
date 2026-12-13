## Why

Agent (Claude Code và các agent khác) hiện chỉ làm việc được với log_nsh bằng cách chạy test headless hoặc nhìn ảnh chụp màn hình: không hỏi được app đang mở gì, không đọc được hàng log app đã đọc và tách cột, không chạy được Command, không xem được log của chính app. Trong khi đó app đã có sẵn những thứ một giao diện cho agent cần: registry Command của Command Palette (mỗi Command có `id` cố định và hàm chạy), `Space` đọc hàng theo số, `search::scan` chạy ngoài luồng UI. Mở những thứ này qua MCP thì agent điều khiển, truy vết log và gỡ lỗi app được trên bản đang chạy.

## What Changes

- **MCP Server** (khái niệm mới): một server MCP chạy trong log_nsh, nghe HTTP chỉ trên `127.0.0.1`, mỗi yêu cầu phải kèm token. Mặc định tắt.
- Lát cắt đầu tiên có sáu tool:
  - `get_state`: Log Space, tab, tab đang hiện, số hàng, Search đang gõ, hàng đang chọn, Follow/Pause, dock, thông báo trên status bar.
  - `read_rows`: các hàng đã tách cột của một Log Space theo số hàng, kèm Source File và số dòng trong file.
  - `search_rows`: tìm trong một Log Space bằng chữ hoặc regex (như Search), trả số hàng khớp và các hàng khớp; không đổi Search người dùng đang gõ.
  - `list_commands`: mọi Command của Command Palette với `id`, tên, Shortcut, trạng thái On/Off, và có chạy được trên tab đang hiện không.
  - `run_command`: chạy một Command theo `id`. Chỉ chạy được khi bật thêm "Allow control". Terminal Command (chạy lệnh trên Device) luôn bị từ chối trong lát cắt này.
  - `app_logs`: các dòng log gần nhất của chính app, lọc theo mức và module.
- Settings có trang mới **Agents**: công tắc MCP Server, công tắc Allow control, cổng, địa chỉ server và nút chép cấu hình kết nối (có token).
- Log của app được giữ thêm trong một bộ đệm vòng trong bộ nhớ (vẫn ghi ra stderr như cũ); thêm dòng log ở các điểm chính (mở Log Space, đọc xong, Device nối/rớt, Command chạy, yêu cầu MCP).
- Ngoài phạm vi, để các change sau: tool có tham số cho Filter/Highlight/Bookmark/mở file, chạy Terminal Command trên Device, đọc cây UI và bấm theo `test_id`, chụp màn hình, số đo hiệu năng.

## Capabilities

### New Capabilities
- `mcp-server`: MCP Server là gì, bật/tắt, nghe ở đâu và xác thực thế nào, sáu tool của lát cắt đầu (đầu vào, đầu ra, giới hạn, lỗi), mức chỉ đọc và mức điều khiển, việc tool không làm đổi thứ người dùng đang xem trừ `run_command`.

### Modified Capabilities
- `settings`: thêm trang **Agents** (sau Memory) chứa MCP Server, Allow control và Port.

## Impact

- `crates/log_nsh/src/mcp/` (mới): server, cầu nối sang luồng UI, các tool.
- `crates/log_nsh/src/palette_ui.rs`: chạy Command theo `id` không qua ô palette; tách phần "Command nào chạy được trên tab này" để `list_commands` dùng chung.
- `crates/log_nsh/src/search.rs`: `scan` nhận điều kiện huỷ từ ngoài thay vì chỉ đọc bộ đếm của Search người dùng.
- `crates/log_nsh/src/prefs.rs`, `settings.rs`: trang Agents, ba cài đặt mới.
- `crates/log_nsh/src/main.rs`, `lib.rs`: logger có bộ đệm vòng; khởi động và dừng server theo cài đặt.
- Dependency mới của log_nsh: `rmcp` (SDK Rust chính thức của MCP) cùng tầng HTTP nó cần; `getrandom` (đã có trong lock file) để tạo token. `log_core` không đổi dependency.
- `CONTEXT.md` thêm thuật ngữ MCP Server; một ADR ghi quyết định đặt server trong app và hai mức quyền.
- Bảo mật: một cổng cục bộ mới. Mức điều khiển cho agent chạy mọi Command của palette trừ Terminal Command; nội dung log trả cho agent là dữ liệu không tin cậy.
