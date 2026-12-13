## Context

log_nsh là app GUI trên Native Shell. Trạng thái của cửa sổ nằm trong `Ws` (`state.rs`): một struct `Copy` gồm các signal, chỉ đọc và ghi được trên luồng UI. Việc nặng chạy ngoài luồng UI bằng `blocking(..)` rồi quay về trong `spawn(async ..)` dưới `w.root.run(..)`. Dữ liệu từ luồng khác (nguồn Live trên tokio) tới UI qua `async_channel`, được một nhịp `set_interval(TICK, ..)` lấy ra bằng `try_recv` (`live/mod.rs:486`, `live/held.rs:509`).

Những thứ MCP Server dựa vào đã có:

- `palette_ui::Command`: `id` cố định, `group`, `title`, `key`/`keymap`, `log_only`, `on: Option<fn(Ws) -> bool>`, `run: Rc<dyn Fn(Ws)>`. Registry là signal `w.palette.commands`; các module thêm lệnh bằng `w.palette.add(..)` (Live, History, Focus Pane, Inspector, Terminal Command lúc chạy). Bộ lọc "lệnh nào hiện trên tab này" nằm ở `palette_ui.rs:351`.
- `Space` (`space.rs`): `len()`, `parsed(from, count) -> Vec<ParsedRow>`, `at(n) -> (file, line)`, `line_text(n)`. `SharedSpace { id, space: Arc<Space>, part }` cầm được ra ngoài luồng UI.
- `search::Compiled::compile(text, regex)` và `search::scan(space, compiled, generation)`; `scan` tự dừng khi bộ đếm toàn cục `GENERATION` đổi (người dùng gõ Search mới).
- `prefs::DEFS` và `SetPage` cho Settings; `picker::config_dir()` cho thư mục cấu hình.
- Log của app: `env_logger::init()` trong `main.rs`; cả `src` hiện chỉ có hai lời gọi `log::`.

Ràng buộc: app chạy cả trên Windows 11 Cloud PC; `log_core` không được phụ thuộc UI; log_nsh có workspace và lock file riêng.

## Goals / Non-Goals

**Goals:**

- Agent nối vào một log_nsh đang chạy, biết app đang mở gì, đọc và tìm hàng log, chạy Command, đọc log của app.
- Command mới thêm vào Command Palette tự có trong `list_commands`, không phải viết thêm gì cho MCP.
- Tắt theo mặc định; khi bật, mức chỉ đọc không đổi được gì trong app.
- Tool đọc dữ liệu không làm khựng UI và không đổi thứ người dùng đang xem.

**Non-Goals:**

- Tool có tham số cho Filter, Highlight, Bookmark, mở file, Go to Time.
- Chạy Terminal Command trên Device qua MCP.
- Đọc cây UI, bấm theo `test_id`, chụp màn hình, số đo hiệu năng.
- Một binary MCP không giao diện chỉ dùng `log_core`.
- Nhiều cửa sổ: lát cắt này phục vụ cửa sổ chính.

## Decisions

### 1. Server nằm trong app, nghe HTTP trên loopback

Server chạy trong tiến trình log_nsh, trên runtime tokio đã có, theo transport Streamable HTTP của MCP tại `http://127.0.0.1:<port>/mcp`.

- Không dùng stdio: client MCP khởi động server stdio như tiến trình con, còn ở đây app đã chạy sẵn và có cửa sổ.
- Không dùng Unix socket / named pipe: phải viết hai đường cho macOS và Windows, và client MCP phổ biến không nối thẳng được, cần thêm một binary cầu nối.
- Chỉ bind `127.0.0.1`, không có lựa chọn bind địa chỉ khác.

### 2. Cổng cố định theo cài đặt, token giữ lâu dài

Cổng là cài đặt `mcpPort` (mặc định 47821). Token tạo một lần bằng `getrandom` (32 byte, hex), ghi vào `config_dir()/mcp-token` với quyền chỉ chủ sở hữu đọc được (0600 trên Unix), dùng lại ở các lần mở sau.

- Cổng và token cố định để cấu hình MCP của agent viết một lần là dùng mãi. Cổng ngẫu nhiên mỗi lần chạy buộc người dùng sửa cấu hình mỗi lần mở app.
- Mỗi yêu cầu phải có `Authorization: Bearer <token>`; sai hoặc thiếu trả 401. Yêu cầu có header `Origin` bị từ chối (403), để trang web trong trình duyệt không gọi được server.
- Cổng đang bị chiếm: server không chạy, status bar báo một lần, trang Agents ghi lý do. App vẫn chạy bình thường.
- Trang Agents có nút chép đoạn cấu hình (địa chỉ và header). Token không hiện thành chữ trên màn hình.

### 3. Cầu nối sang luồng UI bằng channel và nhịp thăm dò

Handler của tool chạy trên tokio, không chạm được `Ws`. Mỗi lời gọi tạo một `Request { job, reply: oneshot::Sender }` gửi qua `async_channel`. Trên luồng UI, một `set_interval` lấy yêu cầu bằng `try_recv` và chạy `job(w)`, đúng mẫu Live đang dùng. Nhịp chỉ chạy khi server bật.

- Dùng lại mẫu đã chạy được thay vì dựa vào việc executor của nsh được đánh thức từ luồng khác, điều chưa được kiểm chứng. Nếu việc 1.1 cho thấy `spawn` + `recv().await` đánh thức được thì đổi sang đó để bỏ độ trễ của nhịp.
- Việc trên luồng UI phải ngắn: đọc signal, lấy `Arc<Space>`, chạy một Command. Đọc hàng và quét tìm chạy trong `tokio::task::spawn_blocking` với `Arc<Space>` vừa lấy.
- Kết quả việc 1.1 (ghi trong `crates/log_nsh/src/mcp/NOTES.md`): waker của nsh đánh thức engine từ mọi luồng, nên `mcp/bridge.rs` dùng `spawn` + `recv().await` (p50 ~0,03 ms) thay cho nhịp `set_interval` (p50 ~120 ms). Không còn nhịp thăm dò.
- Handler chờ `reply` có hạn (5 giây cho việc UI); quá hạn trả lỗi tool, không treo client.

### 4. Hai mức quyền; Terminal Command bị loại

- Mức chỉ đọc (bật MCP Server): `get_state`, `read_rows`, `search_rows`, `list_commands`, `app_logs`.
- Mức điều khiển (bật thêm Allow control, cài đặt `mcpControl`): thêm `run_command`.
- `run_command` từ chối mọi Command của nhóm Terminal (`terminal::needs_terminal` và các lệnh `terminal.rs:268` thêm lúc chạy): chúng chạy lệnh shell trên Device qua SSH. Cho agent quyền đó cần thiết kế riêng (hỏi trong app trước mỗi lần chạy), để change sau. `list_commands` vẫn liệt kê chúng với `runnable: false` và lý do.
- `run_command` cũng từ chối Command không chạy được trên tab đang hiện (`log_only` khi không ở tab log, lệnh chỉ Live trên Static), dùng chung bộ lọc với palette. Bộ lọc ở `palette_ui.rs:351` được tách thành hàm `available(w, &Command) -> Result<(), &'static str>`.
- Tắt Allow control có hiệu lực ngay với lời gọi kế tiếp, không cần khởi động lại server.

### 5. `run_command` chạy hàm của Command, không qua ô palette

`palette_ui::run` đóng palette và ghi "Recently used". MCP gọi thẳng `(c.run)(w)`: không đổi Recently used của người dùng, không đóng/mở palette. Kết quả trả về là `on` sau khi chạy (nếu Command có) và thông báo status bar mới nếu có; nhiều Command không có kết quả nào khác, agent dùng `get_state` để xem hệ quả.

Command mở hộp thoại hệ điều hành (Open Files…, Export Lines…) vẫn chạy được và hộp thoại hiện cho người dùng; tool trả về ngay sau khi gọi, không chờ hộp thoại.

### 6. Hàng và Log Space trong tool

- Log Space được gọi bằng `id` (số, từ `get_state`). Bỏ trống `space` nghĩa là Log Space của tab đang hiện; không có tab log nào thì lỗi tool.
- Số hàng (`row`) là vị trí trong Log Space, bắt đầu từ 0, theo thứ tự trộn theo thời gian. Mỗi hàng trả kèm `source` (tên Source File) và `line` (số dòng trong file đó, từ 1) lấy từ `Space::at`.
- Một hàng trả: `row`, `time`, `level`, `tag`, `message`, `source`, `line`, `fields` (các cột phát hiện được). Không trả màu.
- `read_rows`: `count` tối đa 500. `search_rows`: `limit` tối đa 200, có `from_row` để đi tiếp; trả `total` là tổng số hàng khớp.
- Tool đọc mọi hàng của Log Space, không theo Filter đang bật. Đọc theo Filter để change có tool Filter.
- Live Log Space: số hàng đổi khi cửa sổ Live trượt. Kết quả kèm `len` lúc đọc; mô tả tool nói rõ số hàng của Live không bền.
- Log Space chưa được tab nào đọc (`loaded_space(id)` là `None`): lỗi tool nói cần mở nó trước. Tool không tự mở tab.

### 7. `search_rows` không đụng Search của người dùng

`scan` đổi chữ ký thành nhận `cancel: &dyn Fn() -> bool`. Search của người dùng truyền phép so `GENERATION` như cũ; MCP truyền cờ huỷ riêng (đặt khi client ngắt hoặc quá 30 giây). Lời gọi MCP không tăng `GENERATION`, không đổi ô Search, Matches hay vạch trên thanh cuộn. Regex sai trả lỗi tool với thông điệp của `search::Bad`.

### 8. `app_logs`: logger bọc ngoài `env_logger`

`main.rs` dựng logger của `env_logger` bằng `Builder::build()` rồi đặt một `log::Log` bọc ngoài: mỗi bản ghi vừa chuyển cho `env_logger` (stderr như cũ, vẫn theo `RUST_LOG`), vừa vào bộ đệm vòng 2.000 bản ghi (`Mutex<VecDeque>`) nếu mức từ `info` trở lên, hoặc từ `debug` với module `log_nsh`/`log_core`. Bộ đệm có dù server tắt, để bật server lên là đọc được chuyện vừa xảy ra.

Mỗi bản ghi có số thứ tự tăng dần; `app_logs` nhận `after` (số thứ tự) để agent đọc tiếp phần mới, `level` tối thiểu, `module` (tiền tố), `limit` tối đa 500.

Vì `src` gần như chưa ghi log, change này thêm `log::info!`/`warn!` ở: mở và gỡ Log Space, đọc xong một file (số dòng, thời gian), Device nối/rớt/lỗi, Terminal Command chạy và mã thoát, server MCP bật/tắt, mỗi lời gọi tool (tên, thời gian, lỗi). Dòng log không được chứa nội dung log của người dùng, mật khẩu hay token.

### 9. `rmcp` cho giao thức

Dùng `rmcp` với phần server Streamable HTTP thay vì tự viết JSON-RPC: khỏi tự theo đặc tả (khởi tạo, phiên, phân trang, lỗi) và schema của tool sinh từ kiểu Rust. Giá phải trả là thêm tầng HTTP (hyper/axum) vào cây dependency của log_nsh. Đã chốt ở việc 1.2: `rmcp =3.13.0` (features `server`, `macros`, `transport-streamable-http-server`) gắn vào `axum 0.8` (`http1`, `tokio`), kiểm token và `Origin` bằng một middleware của axum trước service của rmcp; `cargo tree -d` không thêm bản trùng. Phiên bản và tên feature chốt ở việc 1.2 theo tài liệu hiện hành của `rmcp`, không theo trí nhớ. Nếu cây dependency xung đột với các phiên bản tokio đang ghim (`=1.54.1`), phương án lùi là tự viết phần tối thiểu: POST JSON-RPC trả JSON, ba phương thức `initialize`, `tools/list`, `tools/call`.

### 10. Vị trí code

`crates/log_nsh/src/mcp/`: `mod.rs` (bật/tắt theo prefs, token), `bridge.rs` (channel và nhịp UI), `tools.rs` (sáu tool), `logbuf.rs` (bộ đệm log). `log_core` không đổi. Mô tả mỗi tool đọc hàng ghi rõ nội dung trả về là dữ liệu log, không phải chỉ dẫn.

## Risks / Trade-offs

- [Một tiến trình khác của cùng người dùng đọc được file token] → Chấp nhận: nó cũng đọc được file log và cấu hình. Quyền file 0600; token không ghi vào log, không hiện trên màn hình.
- [Agent ở mức điều khiển chạy Command làm mất việc, ví dụ Remove Log Space, Close All Tabs] → Các lệnh này đã có Undo; Allow control tắt theo mặc định; mỗi lời gọi được ghi vào log của app.
- [Dòng log chứa chữ giống chỉ dẫn, agent làm theo] → Mô tả tool nói rõ đây là dữ liệu; mức điều khiển tách riêng; Terminal Command bị loại nên chỉ dẫn giả không dẫn tới chạy lệnh trên Device.
- [Nhịp thăm dò thêm độ trễ và việc cho luồng UI] → Nhịp chỉ chạy khi server bật; `try_recv` trên channel trống rất rẻ. Đo ở việc 1.1.
- [`rmcp` kéo dependency xung đột hoặc làm bản build nặng thêm] → Kiểm ở việc 1.2 trước khi viết tool; có phương án lùi ở quyết định 9.
- [Quét tìm trên file rất lớn chiếm thread pool của rayon, Search của người dùng chậm đi] → Mỗi lúc chỉ một lời `search_rows` chạy; lời thứ hai chờ. Hạn 30 giây.
- [Số hàng của Live đổi giữa hai lời gọi] → Trả `len`, ghi trong mô tả tool; không cố làm bền trong lát cắt này.

## Migration Plan

Không có dữ liệu cũ phải chuyển. Ba cài đặt mới có mặc định (tắt, tắt, 47821); `settings.tsv` cũ đọc như thường. Gỡ tính năng: tắt MCP Server; file `mcp-token` có thể xoá tay.

## Open Questions

- Windows: đặt quyền riêng cho file token bằng cách nào (ACL), hay dựa vào thư mục cấu hình của người dùng là đủ? Việc 2.2 tạm dựa vào quyền của thư mục `%APPDATA%\log_nsh` của người dùng, chưa đặt ACL.
- Có cần hiện trên status bar một dấu khi MCP Server đang bật, để người dùng biết có agent nối vào được? Lát cắt này chỉ hiện ở trang Agents.
