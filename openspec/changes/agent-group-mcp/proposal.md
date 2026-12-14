## Why

MCP Server hiện chỉ cho agent đọc hàng log và chạy Command không tham số trên tab đang hiện. Agent không mở được file, không đặt được Filter hay Search, không đọc được Bookmark, cột, Device, Settings; và mỗi thao tác của nó đổi luôn màn hình của người dùng. Người dùng muốn agent làm được mọi việc trong app, và điều tra một vấn đề song song trong khi họ vẫn làm việc ở tab của mình (ADR-0025).

## What Changes

- **Agent Group**: mỗi agent có một nhóm tab riêng trên thanh tab (tên client, một màu, thu gọn thành chip quay khi agent đang làm). Tối đa 4 nhóm, mỗi nhóm 8 tab. Nhóm ở lại khi agent ngắt, không lưu qua lần mở app sau.
- **Agent Tab**: tab trong nhóm là một view riêng (Search, Filter, Time Range, cột, hàng đang chọn, Focus Tab) trên dữ liệu dùng chung của Log Space, chạy được khi không hiện trên màn hình.
- **BREAKING** Danh tính của tab thêm mã view: một Log Space có một tab cho mỗi nhóm, không còn đúng một tab.
- **BREAKING** Mọi lời gọi MCP có thay đổi phải ghi `target`: mã Agent Tab hoặc `user`. `run_command` không còn mặc định chạy trên tab đang hiện.
- **Command nhận tham số**: Command mở hộp thoại khai báo tham số; `list_commands` trả schema, `run_command` nhận `args`. Một test bắt Command có hộp thoại mà thiếu schema.
- **Tool mới**: `open_group`, `open_tab`, `list_tabs`, `close_tab`. `get_state` nhận `target` và trả thêm Filter, cột, Bookmark, Focus Tab, Device, Settings. `read_rows` và `search_rows` nhận `target` và `filtered`.
- **Tool chờ tới khi xong**: mở file, nối Device trả về khi việc đã xong hoặc lỗi.
- **BREAKING** Ba mức quyền thay cho hai: thêm "Allow devices" (nối Device, Transfer, Terminal Command), kèm ô "Agents may use this Device" trên từng Device. Terminal Command không còn bị từ chối tuyệt đối; shell tự do vẫn không có.
- Trong phạm vi công tắc, agent chạy được mọi Command, kể cả Command của cả cửa sổ, Settings, Theme, Keymap, và Pause, Clear, thêm/bớt file trên mọi Log Space. Agent không tự bật được ba công tắc quyền.
- Status bar ghi tên agent và việc đã làm khi agent đổi tab của người dùng hoặc dữ liệu dùng chung, kèm Undo khi có. Bookmark và Marker ghi nguồn agent. Log Space agent tạo có dấu riêng.
- "Follow agent" trên chip của nhóm (mặc định tắt) và nút "Apply to my view" trên Agent Tab.

## Capabilities

### New Capabilities
- `agent-group`: Agent Group và Agent Tab: nhóm tab của agent trên thanh tab, view riêng chạy nền, Follow agent, Apply to my view, giới hạn số nhóm và tab, vòng đời của nhóm, thông báo việc agent làm lên thứ của người dùng.

### Modified Capabilities
- `mcp-server`: ba mức quyền thay cho hai; `target` bắt buộc; Command có tham số; tool mới cho nhóm và tab; `get_state`, `read_rows`, `search_rows` theo view; Terminal Command chạy được ở mức Allow devices; tool chờ tới khi xong.
- `log-space`: "Tab theo view" đổi thành một tab cho mỗi nhóm; Log Space agent tạo có dấu riêng.
- `settings`: trang Agents thêm công tắc Allow devices.
- `device-connection`: mỗi Device có ô "Agents may use this Device".

## Impact

- `crates/log_nsh/src/mcp/`: tool mới, `target`, mã nhóm, chờ việc xong (`tools.rs`, `cmds.rs`, `rows.rs`, `space.rs`, `bridge.rs`).
- `palette_ui.rs`, `commands/`: Command thêm schema tham số và chạy trên một view bất kỳ.
- `state.rs`, `saved.rs`: danh tính tab (`TabRef`), `ViewState`, `activate`; `spaces.json` không lưu Agent Tab.
- `search.rs`, `filter_hl.rs`, `focus_pane.rs`: tính Search, Filter và danh sách dòng trên một view, không còn trên signal của cửa sổ; bộ đếm huỷ Search theo view.
- `tab_bar.rs`: vẽ nhóm, chip, Follow agent.
- `prefs.rs`, `settings.rs`, `devices/`: công tắc Allow devices và ô theo Device.
- `terminal.rs`, `commands/run.rs`: chạy Terminal Command từ MCP.
- `status_bar.rs`, `bookmarks.rs`, `marks.rs`: ghi nguồn agent.
- Client MCP đang dùng `run_command` không có `target` sẽ nhận lỗi.
- Không thêm dependency.
