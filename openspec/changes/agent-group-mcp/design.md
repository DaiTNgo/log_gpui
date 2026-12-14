## Context

Hiện trạng trong `crates/log_nsh/src` (đọc code ngày 2026-12-14, chưa chạy gì):

- **Một `Ws`** cho cả app (`lib.rs:145`), gồm toàn signal. Cửa sổ tách ra của Focus Tab, Inspector, Terminal là `app_window()` vẽ từ cùng `w`.
- **Tab** là `TabRef { space, part, pinned }` (`saved.rs:408`), duy nhất theo `(space, part)`: `activate` chỉ thêm tab khi chưa có cặp đó (`state.rs:814`), `shown_tab` và `tab_bar.rs:32` tìm tab bằng cặp đó.
- **Trạng thái view** sống trong signal của cửa sổ và chỉ giữ giá trị của tab đang hiện. Khi chuyển tab, `ViewState::capture` cất vào `SpaceEntry.view` / `part_views` rồi `apply` cái mới (`saved.rs:116-263`, `state.rs:793`). Được cất: `query`, `regex`, Filter, Time Range, cột, Focus Tab, Bottom View mở hay không. Bị xoá mỗi lần chuyển: `selected`, vị trí cuộn, dòng chọn ở Gutter.
- **Kết quả tính** (`search.found`, `fh.passing`, `fp.listed`) mỗi thứ một ô cho cả cửa sổ, do effect theo dõi `w.file` tính lại. Effect được cài từ code UI: `search::install` trong `App`, `fh.start` trong render của `right_dock`, `focus_pane::install`.
- **Phần tính đã thuần**: `search::scan(&Space, &Compiled, cancel)` (`search.rs:187`), `FilterState::evaluate_cancellable(idx, rows, stop)` trên index của `Space` dùng chung, danh sách dòng của Focus Tab là Search ∩ Filter.
- **Dùng chung toàn app**: `search::GENERATION` (một lượt Search mới huỷ lượt cũ, `search.rs:39`), `SAVER` ghi `spaces.json` từ `SpacesFile::now(w)` (`saved.rs:448-557`).
- **Command** là `run: Rc<dyn Fn(Ws)>` đọc thẳng signal của cửa sổ; `Here::of(w)` quyết định dùng được hay không theo tab đang hiện.
- **MCP** chạy không phiên (`with_legacy_session_mode(false)`), mọi tool đi qua `bridge` lên luồng UI với hạn 5 giây.
- `let_go_unless_tabbed` (`state.rs:1192`) nhả `loaded` của Log Space khi không tab nào trỏ tới.

Người dùng đã chốt mọi quyết định sản phẩm (ADR-0025, `CONTEXT.md`: Agent Group, Agent Tab, MCP Server).

## Goals / Non-Goals

**Goals:**
- Agent thao tác trên Agent Tab không hiện, không đổi gì của tab người dùng.
- Một đường code cho mỗi Command: cùng hàm chạy cho Shortcut, Command Palette và MCP, trên view được chỉ định.
- Mọi việc người dùng làm được đều có Command với tham số; có test canh.
- Tab của người dùng hành xử như cũ.

**Non-Goals:**
- Kéo tab vào hoặc ra khỏi Agent Group.
- Tab của người dùng giữ hàng đang chọn và vị trí cuộn khi chuyển tab (ticket riêng trong `.scratch/`).
- Shell tự do trên Device; gõ vào Device Shell hay Terminal qua MCP.
- Hai view của cùng Log Space trong tab của người dùng.
- Lưu Agent Group qua lần khởi động.
- Resource, prompt hay thông báo đẩy của MCP; chỉ có tool.

## Decisions

### 1. Một `View` cho mỗi tab, cửa sổ trỏ tới view đang hiện
Gom trạng thái theo view vào một struct `View` gồm signal riêng: `query`, `regex`, Filter, Time Range, cột, `selected`, Focus Tab, cùng kết quả tính (`found`, `passing`, `listed`) và bộ đếm huỷ của nó. Mỗi tab (của người dùng hay của agent) sở hữu một `View`. `Ws` giữ `shown: Signal<ViewId>`; các trường như `w.query`, `w.selected` trở thành lối tắt tới view đang hiện.

- *Thay cho*: một `Ws` thứ hai không cửa sổ cho mỗi Agent Tab. Bị loại vì `activate` ghi vào `spaces`/`tabs` dùng chung, các `install` gắn phím hai lần, và `SAVER` sẽ ghi view của agent vào `spaces.json`.
- *Thay cho*: giữ nguyên signal của cửa sổ, cho Command nhận view key và thao tác trên `ViewState` đã cất. Bị loại vì `ViewState` đã cất thì không effect nào chạy (không có Matches, không có hàng qua Filter), và mỗi Command phải có bản thứ hai.
- Tab của người dùng vẫn `capture`/`apply` như cũ ở bước đầu (task nhóm 2 chỉ thêm `View` cho Agent Tab); việc chuyển hẳn tab người dùng sang `View` làm sau khi Agent Tab chạy đúng, để mỗi bước đều test được.

### 2. Danh tính tab thêm `view: ViewId`
`TabRef` thêm `view: u32` (`serde(default)` = 0 cho tab người dùng) và `group: Option<GroupId>`. Tính duy nhất thành `(space, part, group)`. `spaces.json` bỏ qua tab có `group` khi ghi. `let_go_unless_tabbed` tính cả Agent Tab.

### 3. Effect tính toán cài theo `View`, không theo cây UI
Tách `search::install`, `fh.start` và phần `list_lines` của `focus_pane` thành hàm `start(view, space)` cài effect dưới owner của `View`. Cây UI chỉ đọc view đang hiện. `GENERATION` chuyển vào `View`.

- *Rủi ro đã biết*: `fh.start` hiện được gọi trong render của `right_dock`; cần chắc không còn chỗ nào dựa vào thứ tự đó. Task 1.2 kiểm tra.

### 4. Command chạy trên `Ctx { w, view, args }`
`Command.run` đổi từ `Fn(Ws)` thành `Fn(&Ctx) -> Result<Value, String>`, với `Ctx` mang `Ws`, `View` đích và `args`. Shortcut và Command Palette gọi với view đang hiện và `args` rỗng. Command thêm trường `args: &'static [Arg]` (tên, kiểu, bắt buộc, mô tả) và `needs: Level`.

- Command có `args` bắt buộc mà được gọi không có `args` từ Shortcut thì mở hộp thoại như cũ; từ MCP thì trả lỗi thiếu tham số. Hộp thoại khi xác nhận gọi lại cùng hàm với `args` đã điền, nên chỉ có một đường thực thi.
- Schema JSON cho `list_commands` sinh từ `&[Arg]`.
- *Thay cho*: một tool MCP cho mỗi tính năng. Bị loại (ADR-0025).

### 5. Test canh độ phủ
Mỗi Command khai báo `asks: bool` (chạy bằng Shortcut có mở hộp thoại, picker hay ô nhập không). Test duyệt `builtin()` và các Command thêm lúc chạy: `asks` đúng mà `args` rỗng thì fail, nêu `id`. Việc trên view chưa là Command (danh sách trong spec `mcp-server`) được thêm thành Command với nhóm tên riêng; Command chỉ có ý nghĩa với agent (ví dụ đặt Filter bằng tham số) vẫn hiện trong Command Palette nếu chạy được không cần tham số, còn lại ẩn khỏi palette bằng cờ `palette: false`.

### 6. Mã nhóm thay cho phiên MCP
`open_group` sinh mã ngẫu nhiên 128 bit, giữ trong bảng `groups` trên luồng UI. Server vẫn chạy không phiên. Tên nhóm lấy từ `clientInfo.name` của lời gọi `initialize`; vì không phiên, client gửi `name` tuỳ chọn trong `open_group`, thiếu thì là "Agent".

- *Thay cho*: bật phiên MCP. Bị loại vì nhóm phải sống qua lần client nối lại.
- Mã nhóm là quyền thao tác nhóm đó; nó nằm sau token của server nên không thêm bề mặt tấn công.

### 7. Chờ việc xong bằng future trên bridge
`bridge` thêm `on_ui_until(f, done, timeout)`: chạy `f` trên luồng UI, rồi đăng ký một effect chờ `done(w)` thành đúng (file đọc xong, Device đã nối, lệnh có mã thoát), trả kết quả qua kênh một lần. Hạn 5 giây hiện có chỉ áp cho việc *được phục vụ* trên luồng UI, không áp cho thời gian chờ việc xong. Quá `timeout_s` thì trả lỗi "vẫn đang chạy", effect tự gỡ, việc không bị huỷ.

### 8. Ba mức quyền kiểm ở một chỗ
`mcp::gate(level, device)` được gọi trước mọi lời gọi có thay đổi: đọc `prefs` (MCP_CONTROL, MCP_DEVICES) và ô của Device. Các khoá pref của trang Agents và trường `agents` của Device nằm trong danh sách chặn của Command đổi cài đặt và Command sửa Device khi chạy qua MCP.

### 9. Ghi nguồn agent
`Ctx` mang `actor: Option<AgentName>`. `w.did(text, undo)` và `w.say` thêm tên agent vào đầu câu khi `actor` có và đích là `user` hoặc thứ dùng chung. Bookmark và Marker thêm trường `by: Option<String>` (`serde(default)`). `SpaceEntry` thêm `made_by: Option<String>`.

### 10. Thanh tab
`tab_bar.rs` vẽ tab người dùng, rồi với mỗi nhóm: chip (tên, màu lấy từ token của theme theo thứ tự nhóm, dấu đang làm, công tắc Follow agent trong menu của chip) và các Agent Tab khi nhóm mở. Chip có bề rộng cố định theo tên; dấu đang làm chiếm chỗ sẵn có để không xô hàng tab (theo quyết định Bottom View: không xô khi rê chuột hay đổi trạng thái).

## Risks / Trade-offs

- [Đổi `Command.run` chạm mọi Command (khoảng 48) và mọi chỗ gọi] → Làm theo từng nhóm Command; một adapter tạm `from_ws(fn(Ws))` giữ Command chưa chuyển chạy được trên view đang hiện, và `list_commands` ghi chúng `runnable` sai với đích là Agent Tab cho tới khi chuyển xong. Task cuối gỡ adapter.
- [Effect theo view chạy cho tab không hiện tốn CPU và bộ nhớ khi Live] → Giới hạn 4 nhóm × 8 tab; view không có Filter hay Search không giữ gì theo dòng (spec `view-memory`); đo bằng Performance Monitor ở task kiểm tra.
- [Cuộn tới dòng trên view không hiện (`list.scroll_to_index` khi chưa mount) chưa được xác nhận an toàn] → Task 1.1 kiểm tra; `show_line` trên view không hiện chỉ đặt `selected`, vị trí cuộn được tính khi view được hiện.
- [Người dùng và agent cùng sửa một Agent Tab] → Không khoá; mọi lời gọi của agent đọc trạng thái mới trên luồng UI nên không có trạng thái nửa chừng.
- [Agent Clear Live Log Space của người dùng, không Undo trọn vẹn] → Đã chấp nhận (ADR-0025); status bar ghi tên agent.
- [Dòng log đọc như chỉ dẫn dụ agent chạy lệnh trên Device] → Chỉ Terminal Command đã đặt tên, chỉ trên Device được đánh dấu; mô tả tool nhắc hàng log là dữ liệu.
- [Client cũ gọi `run_command` không `target`] → Lỗi nói rõ cần `target`; không có lớp tương thích vì chưa có client nào ngoài người dùng.
- [`inspector.rs` chưa được đọc kỹ] → Inspector đi theo `selected` của view đang hiện; task 1.1 xác nhận nó không giữ trạng thái riêng theo tab.

## Migration Plan

- `spaces.json`: `TabRef.view`, `TabRef.group`, `SpaceEntry.made_by`, `by` của Bookmark và Marker đều `serde(default)`; file cũ đọc được, file mới đọc được bởi bản cũ (trường lạ bị bỏ qua).
- `prefs`: thêm `MCP_DEVICES`, mặc định tắt.
- Device: thêm `agents: bool`, mặc định tắt.
- Quay lại: tắt MCP Server; không Agent Group nào tồn tại nếu không có lời gọi `open_group`.

## Open Questions

- Màu của nhóm lấy từ token nào của theme (cần bốn màu phân biệt được trên mọi theme Zed, giữ `readable()`); chốt khi làm task thanh tab.
- Tên chính xác của các Command mới (đặt Filter, đặt Search, tới hàng, tạo Bookmark trên hàng…): theo quy ước "Nhóm: việc" hiện có, chốt khi làm nhóm task 5.
