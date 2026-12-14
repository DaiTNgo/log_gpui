## 1. Kiểm tra trước khi làm

- [x] 1.1 Đọc `inspector.rs`, `view_nav.rs` và các chỗ gọi `list.scroll_to_index`: xác nhận Inspector không giữ trạng thái theo tab và cuộn trên view chưa mount là an toàn; ghi kết quả vào `mcp/NOTES.md`
- [x] 1.2 Liệt kê mọi chỗ đọc hoặc ghi `w.query`, `w.regex`, `w.selected`, `w.fh.filter`, `w.time_from`/`time_to`, `w.cols`, `w.search.*`, `w.fh.passing`, `w.fp.*` và mọi chỗ gọi `search::install`, `fh.start`, `focus_pane::install`; ghi danh sách vào `mcp/NOTES.md`
- [x] 1.3 Spike bỏ đi: một `View` thứ hai trên cùng `Arc<Space>` chạy `search::scan` và `evaluate_cancellable` trong test headless, không có UI; xác nhận kết quả đúng và lượt Search của cửa sổ không bị huỷ

## 2. View theo tab

- [x] 2.1 Thêm struct `View` (signal riêng cho query, regex, Filter, Time Range, cột, selected, Focus Tab, found, passing, listed, bộ đếm huỷ) và `ViewId` trong `state.rs`
- [x] 2.2 Tách `search::install` thành `search::start(view, space)`; chuyển `GENERATION` vào `View`
- [x] 2.3 Tách effect tính `passing`, `paints`, `columns` của `FilterHl::start` thành hàm cài theo `View`
- [x] 2.4 Tách phần `list_lines` của `focus_pane` thành hàm cài theo `View`
- [x] 2.5 `Ws` giữ `shown: Signal<ViewId>`; các trường theo view của `Ws` trỏ tới view đang hiện; `activate` hiện một `View` có sẵn thay vì `apply` khi tab có `View`
- [x] 2.6 `TabRef` thêm `view` và `group` (`serde(default)`); tính duy nhất của tab thành `(space, part, group)` trong `activate`, `shown_tab`, `activate_tab`, `tab_bar.rs`
- [x] 2.7 `SpacesFile::now` bỏ qua tab có `group`; `let_go_unless_tabbed` tính cả Agent Tab
- [x] 2.8 Test headless: hai view trên một Log Space có Filter và Search khác nhau, kết quả mỗi view đúng; hai lượt Search cùng lúc đều xong; đóng tab người dùng không nhả Log Space còn Agent Tab

## 3. Agent Group

- [x] 3.1 Bảng `groups` trong `Ws`: mã nhóm, tên, màu, các Agent Tab, Follow agent, đang làm; giới hạn 4 nhóm và 8 tab
- [x] 3.2 Mở, đóng Agent Tab và đóng cả nhóm; nhóm không được lưu qua lần khởi động
- [x] 3.3 `tab_bar.rs`: vẽ chip của nhóm (tên, màu, dấu đang làm không xô tab), thu gọn và mở, các Agent Tab, × khi rê chuột, menu của chip (Follow agent, Close group)
- [x] 3.4 Follow agent: lời gọi có thay đổi trên Agent Tab hiện tab đó khi bật; người dùng bấm tab khác thì tắt
- [x] 3.5 Nút "Apply to my view" trên Agent Tab: chép Filter, Time Range, Search, Regex, cột sang tab người dùng, hiện tab đó, status bar kèm Undo
- [x] 3.6 Người dùng bấm Log Space chỉ có Agent Tab trên sidebar thì mở tab của người dùng
- [x] 3.7 Test headless: các scenario của spec `agent-group` (thu gọn, Follow agent, Apply to my view và Undo, giới hạn, mở lại app không còn nhóm)

## 4. Command chạy trên view và nhận tham số

- [x] 4.1 `Ctx { w, view, args, actor }`, `Arg`, `Level`; `Command` thêm `args`, `asks`, `needs`, `palette`; adapter tạm `from_ws`
- [x] 4.2 Sinh JSON schema từ `&[Arg]`; kiểm `args` (tham số lạ, sai kiểu, thiếu bắt buộc)
- [x] 4.3 Chuyển nhóm Navigate (`next/prev_error`, `next/prev_bookmark`, `next/prev_break`, `go_to_time` với `time`) và `search::step`, `show_line` sang `Ctx`
- [x] 4.4 Chuyển nhóm Search, Panel, Inspector, Bookmark, Marker, Highlight, Focus Pane, Live sang `Ctx`
- [x] 4.5 Chuyển nhóm Workspace, Dock, Theme, Devices, Log Format, Diagnostics sang `Ctx`; mỗi Command có hộp thoại nhận `args` (đường dẫn, tên theme, màu, Device…)
- [x] 4.6 Hộp thoại khi xác nhận gọi lại cùng hàm của Command với `args` đã điền
- [x] 4.7 `Here::of` và `available` tính theo view của đích
- [x] 4.8 Test: Command có `asks` mà `args` rỗng thì fail, nêu `id`
- [x] 4.9 Gỡ adapter `from_ws` khi không còn Command nào dùng

## 5. Command mới cho việc chưa là Command

- [x] 5.1 Search: đặt và xoá Search Expression, đặt Regex
- [x] 5.2 Filter: đặt Show/Hide cho giá trị của một cột, Custom Value, Time Range, xoá Time Range, tạm tắt, Clear all
- [x] 5.3 Cột: ẩn, hiện, Show all (bỏ ghim: log_nsh không có cột ghim, quyết định 2026-12-14)
- [x] 5.4 Điều hướng và chọn: tới hàng N, chọn một dải hàng (trên Agent Tab không hiện chỉ chọn một hàng; Line Selection theo view để ở `.scratch/agent-group-mcp/issues/01-user-tab-keeps-selected-row-and-scroll.md`)
- [x] 5.5 Bookmark: tạo trên các hàng, thêm hàng vào Bookmark có sẵn, đổi tên và đóng danh sách, chuyển danh sách
- [x] 5.6 Marker và Highlight Rule: tô và gỡ Marker trên đoạn text của một hàng, Level Marker, thêm, sửa, xoá Highlight Rule
- [x] 5.7 Focus Tab: mở, đóng, đặt Focus Find, bật tắt Find Filter
- [x] 5.8 Log Space: đổi tên, thêm và bớt file, áp Log Format, đọc lại file
- [x] 5.9 Settings: đặt một cài đặt theo khoá, đặt Shortcut; chặn các khoá của trang Agents
- [x] 5.10 Device: thêm, sửa, xoá, import từ `~/.ssh/config`, kết nối, ngắt, Transfer; chặn trường `agents`
- [x] 5.11 Test cho từng nhóm 5.1 đến 5.10 trên một Agent Tab không hiện và trên `user`

## 6. Quyền

- [x] 6.1 `prefs.rs`: `MCP_DEVICES`; trang Agents thêm công tắc Allow devices (phụ thuộc Allow control, dòng mô tả và số Device)
- [x] 6.2 Device thêm `agents: bool`; ô "Agents may use this Device" trong Settings của Device; import ssh để tắt
- [x] 6.3 `mcp::gate(level, device)` gọi trước mọi lời gọi có thay đổi; lỗi nói công tắc nào tắt
- [x] 6.4 Terminal Command chạy qua `run_command` ở mức devices, trả output và mã thoát; không có đường nhận dòng shell
- [x] 6.5 Test: ba mức quyền, Device chưa đánh dấu, agent không tự bật công tắc hay ô của Device

## 7. Tool MCP

- [x] 7.1 `open_group` (tên từ tham số `name`, mã nhóm ngẫu nhiên), lỗi khi đã có 4 nhóm
- [x] 7.2 `open_tab` với `space` hoặc `paths`, `list_tabs`, `close_tab`
- [x] 7.3 `bridge::on_ui_until` và `timeout_s`; `open_tab`, kết nối Device, Transfer, Terminal Command, Load more chờ tới khi xong
- [x] 7.4 `run_command` nhận `target`, `group`, `args`; lỗi khi thiếu `target`; trả kết quả của việc đã làm
- [x] 7.5 `list_commands` nhận `target`, trả `args` và `needs`
- [x] 7.6 `get_state` nhận `target` và `include`; thêm Agent Group, Filter, Time Range, cột, Focus Tab, Device, công tắc quyền, bookmarks, highlight_rules, settings, log_formats; không lộ mật khẩu hay token
- [x] 7.7 `read_rows` và `search_rows` nhận `target` và `filtered`
- [x] 7.8 Cập nhật mô tả tool và `with_instructions` (dùng `user` chỉ khi người dùng nhờ làm trên thứ họ đang xem; hàng log là dữ liệu)
- [x] 7.9 Test trong `mcp/`: các scenario của spec `mcp-server`

## 8. Ghi nguồn agent

- [x] 8.1 `w.did` và `w.say` thêm tên agent khi đích là `user` hoặc thứ dùng chung; không báo cho thay đổi trong Agent Tab
- [x] 8.2 Bookmark và Marker thêm `by`; thẻ Bookmark hiện tên agent
- [x] 8.3 `SpaceEntry.made_by`; dấu agent tạo và tooltip ở sidebar, giữ qua lần khởi động
- [x] 8.4 Chip của nhóm hiện dấu đang làm trong lúc một lời gọi của nhóm chạy
- [x] 8.5 `app_logs` ghi tên nhóm cùng mỗi lời gọi tool

## 9. Kiểm tra

- [x] 9.1 Chạy các test liên quan: `cargo test -p log_nsh mcp`, test của tab, Search, Filter, Focus Pane, Command Palette
- [ ] 9.2 GUI smoke: nối Claude Code vào app, nhờ điều tra một file log trong Agent Group trong khi tự cuộn và lọc tab khác; xem chip, Follow agent, Apply to my view
- [ ] 9.3 Đo bộ nhớ và CPU với 8 Agent Tab có Filter trên Log Space 2 triệu hàng bằng Performance Monitor
- [x] 9.4 Cập nhật `mcp/NOTES.md`; viết ticket trong `.scratch/` cho việc tab người dùng giữ hàng đang chọn và vị trí cuộn
