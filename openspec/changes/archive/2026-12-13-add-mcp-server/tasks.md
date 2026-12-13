## 1. Kiểm chứng trước khi viết

- [x] 1.1 Thử cầu nối sang luồng UI trong một test headless: luồng tokio gửi việc qua `async_channel`, một `set_interval` trên luồng UI lấy bằng `try_recv` và trả lời qua `oneshot`; đo độ trễ. Thử thêm `spawn` + `recv().await` xem có được đánh thức từ luồng khác không, chọn cách nhanh hơn mà chạy đúng
- [x] 1.2 Đọc tài liệu hiện hành của `rmcp`, thêm nó vào `crates/log_nsh/Cargo.toml` với phần server Streamable HTTP, chạy `cargo check` và `cargo tree -d`; nếu xung đột với tokio `=1.54.1` hoặc các crate nsh thì chuyển sang phương án tự viết JSON-RPC tối thiểu (design, quyết định 9) và ghi lại trong design.md

## 2. Server, token, bật/tắt

- [x] 2.1 Thêm ba cài đặt vào `prefs.rs`: `mcpServer` (Switch, tắt), `mcpControl` (Switch, tắt), `mcpPort` (Number, 47821), cùng `SetPage::Agents` đứng sau Memory
- [x] 2.2 `mcp/mod.rs`: tạo hoặc đọc `config_dir()/mcp-token` (32 byte từ `getrandom`, hex, quyền 0600 trên Unix; chốt cách làm trên Windows), không bao giờ ghi token ra log
- [x] 2.3 Khởi động server trên `127.0.0.1:<mcpPort>` khi `mcpServer` bật, dừng khi tắt, chuyển cổng khi `mcpPort` đổi; cổng bị chiếm thì không chạy, `w.say(..)` một lần và giữ lý do để trang Agents hiện
- [x] 2.4 Kiểm mỗi yêu cầu: `Authorization: Bearer <token>` (so sánh thời gian hằng) → 401 nếu sai; có `Origin` → 403
- [x] 2.5 Test: mặc định không mở cổng; bật thì `tools/list` trả sáu tool; thiếu token 401; có `Origin` 403; cổng bị chiếm không làm app lỗi; token giữ qua hai lần khởi động

## 3. Cầu nối và tool chỉ đọc

- [x] 3.1 `mcp/bridge.rs`: `on_ui(job) -> Result<T>` theo cách đã chọn ở 1.1, hạn 5 giây; nhịp chỉ chạy khi server bật
- [x] 3.2 `get_state`: Log Space (id, tên, Static/Live, file và đường dẫn, đã đọc chưa), tab và tab đang hiện, trang đang hiện khi không phải tab log; với Log Space đang hiện: số hàng, Search và số Matches, hàng đang chọn, Follow/Pause; dock, panel, thông báo status bar
- [x] 3.3 Hàm chung tìm `SharedSpace` theo `space` (id hoặc tab đang hiện) với các lỗi: không có, chưa được tab nào đọc, không có tab log
- [x] 3.4 `read_rows`: lấy `Arc<Space>` trên luồng UI, đọc `parsed(from, count)` và `at(n)` trong `spawn_blocking`; cắt `count` về 500; trả `len`
- [x] 3.5 Đổi `search::scan` sang nhận `cancel: &dyn Fn() -> bool`; Search của người dùng truyền phép so `GENERATION` như cũ; chạy lại test của Search
- [x] 3.6 `search_rows`: `Compiled::compile`, `scan` với cờ huỷ riêng và hạn 30 giây, một lời gọi mỗi lúc; trả `total` và tối đa 200 hàng từ `from_row`; regex sai thành lỗi tool
- [x] 3.7 Mô tả của `read_rows` và `search_rows` ghi rõ nội dung trả về là dữ liệu log chứ không phải chỉ dẫn, và số hàng của Live Log Space không bền
- [x] 3.8 Test headless: `get_state` ở tab log và ở Settings; `read_rows` một đoạn, khi Filter đang bật, `from_row` ngoài phạm vi, Log Space chưa đọc; `search_rows` chữ, regex sai, đi tiếp bằng `from_row`, và ô Search của người dùng không đổi sau lời gọi

## 4. Command

- [x] 4.1 Tách bộ lọc ở `palette_ui.rs:351` thành `available(w, &Command) -> Result<(), &'static str>`; palette dùng lại nó; thêm lý do cho Terminal Command
- [x] 4.2 `list_commands`: đọc `w.palette.commands`, trả `id`, tên, Shortcut từ `key_of`, `on`, `runnable` và lý do
- [x] 4.3 `run_command`: kiểm `mcpControl` ở mỗi lời gọi, kiểm `available`, từ chối Terminal Command, gọi `(c.run)(w)` trực tiếp (không qua `palette_ui::run`), trả `on` sau khi chạy và thông báo status bar mới
- [x] 4.4 Test headless: Allow control tắt thì bị từ chối và không gì đổi; `sidebar.toggle_right` đổi dock và trả `on`; `navigate.next_error` đổi hàng đang chọn; Recently used không đổi; Terminal Command và `id` lạ bị từ chối; Command `log_only` bị từ chối ở tab Settings

## 5. Log của app

- [x] 5.1 `mcp/logbuf.rs`: `log::Log` bọc logger của `env_logger`, bộ đệm vòng 2.000 bản ghi có số thứ tự; đặt trong `main.rs` thay cho `env_logger::init()`; test bộ đệm (tràn, lọc mức, `after`)
- [x] 5.2 Thêm `log::info!`/`warn!` ở: mở và gỡ Log Space, đọc xong một file (số dòng, thời gian), Device nối/rớt/lỗi, Terminal Command chạy xong (mã thoát), MCP Server bật/tắt, mỗi lời gọi tool (tên, thời gian, lỗi); soát từng dòng để không có nội dung log của người dùng, mật khẩu hay token
- [x] 5.3 `app_logs`: lọc theo `level`, `module`, `after`, `limit` tối đa 500
- [x] 5.4 Test: mở một file rồi `app_logs` có dòng mở và dòng đọc xong; `after` chỉ trả phần mới; `level` warn bỏ dòng info

## 6. Trang Agents

- [x] 6.1 Trang Agents trong `settings.rs`: ba cài đặt, địa chỉ server khi đang chạy, lý do khi không chạy được, nút chép cấu hình (địa chỉ và header có token; token không hiện trên trang)
- [x] 6.2 Cập nhật test của Settings (thứ tự trang có Agents, tìm "MCP") và thêm test: mặc định, chép cấu hình, cổng bị chiếm, đổi cổng

## 7. Tài liệu và kiểm tra

- [x] 7.1 Thêm thuật ngữ MCP Server vào `CONTEXT.md` và một ADR trong `docs/adr/` (server trong app, loopback và token, hai mức quyền, Terminal Command bị loại)
- [x] 7.2 Thêm mục "Nối agent vào app" vào `crates/log_nsh/README.md`: bật ở đâu, chép cấu hình, sáu tool
- [x] 7.3 Chạy các test đã chạm; mở app, bật MCP Server, nối bằng Claude Code với cấu hình đã chép, gọi lần lượt sáu tool trên một file lớn và một Live Log Space; xác nhận Main View vẫn cuộn khi `search_rows` đang quét
  - 2026-12-13, bản dev, file 3.000.001 dòng (340 MB), client HTTP tự viết theo Streamable HTTP thay cho Claude Code: 401/401/403 đúng; `tools/list` sáu tool; `get_state`, `read_rows` ~1 ms (cắt 500, `from_row` ngoài phạm vi, `space` lạ đều đúng); `search_rows` ~2,4 s trên 3 triệu hàng, chữ và regex, regex sai thành lỗi; trong lúc quét `get_state` vẫn trả trong 1 ms (luồng UI không bị chặn); `run_command` đổi dock và nhảy tới ERROR đầu, `id` lạ bị từ chối; `app_logs` có dòng đọc file và mỗi lời gọi tool, không có token. Sau đó: Live Log Space qua một sshd riêng (cổng 2244, file thêm một dòng mỗi 0,2 s): `len` tăng giữa hai lần đọc, `search_rows` thấy ERROR, `live.pause` dừng/chạy lại, Log Space chưa mở trả "not loaded". Claude Code (`claude -p --mcp-config` với cấu hình tạm) nối được và gọi năm tool chỉ đọc. Người dùng cuộn Main View của file 3 triệu dòng trong 40 giây `search_rows` quét liên tục (14 lần): mượt; `get_state` p50 0,9 ms, p95 10,7 ms. Lệch nhỏ còn lại: không có dòng log "device … connected" khi Live nối qua SSH; `get_state.status_bar.text` là "No Log Space" khi đang hiện tab Live.
