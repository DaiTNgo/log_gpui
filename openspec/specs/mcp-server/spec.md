# mcp-server Specification

## Purpose
MCP Server là server MCP chạy trong log_nsh, nghe HTTP chỉ trên `127.0.0.1` và đòi token, để agent biết app đang mở gì, đọc và tìm hàng log, chạy Command của Command Palette (khi bật Allow control, trừ Terminal Command) và đọc log của chính app.

## Requirements
### Requirement: MCP Server tắt theo mặc định và chỉ nghe trên máy này
Hệ thống SHALL có một MCP Server chạy trong app, tắt theo mặc định. Khi cài đặt MCP Server bật, server SHALL nghe HTTP tại `http://127.0.0.1:<Port>/mcp` và SHALL NOT nghe trên địa chỉ nào khác. Bật hay tắt cài đặt SHALL có hiệu lực ngay, không cần khởi động lại app. Nếu cổng đang bị chiếm, server SHALL NOT chạy, status bar SHALL báo một lần, và phần còn lại của app SHALL chạy bình thường.

#### Scenario: Mặc định tắt
- **WHEN** người dùng mở app lần đầu
- **THEN** không có cổng nào được mở, và nối tới `127.0.0.1:47821` bị từ chối

#### Scenario: Bật trong Settings
- **WHEN** người dùng bật MCP Server ở Settings › Agents với Port 47821
- **THEN** một client MCP có token đúng nối được tới `http://127.0.0.1:47821/mcp` và thấy sáu tool

#### Scenario: Cổng bị chiếm
- **WHEN** người dùng bật MCP Server trong khi một chương trình khác đang nghe cổng 47821
- **THEN** status bar báo không mở được cổng 47821, trang Agents ghi lý do, và Log Space đang xem vẫn cuộn và tìm được

### Requirement: Mỗi yêu cầu phải có token
MCP Server SHALL chỉ nhận yêu cầu có header `Authorization: Bearer <token>` khớp token của app, và SHALL trả 401 cho yêu cầu thiếu hoặc sai token. Server SHALL từ chối (403) yêu cầu có header `Origin`. Token SHALL được tạo ngẫu nhiên một lần, giữ trong file `mcp-token` ở thư mục cấu hình, dùng lại qua các lần mở app, và SHALL NOT xuất hiện trong log của app hay thành chữ trên màn hình.

#### Scenario: Thiếu token
- **WHEN** một client gửi yêu cầu `tools/list` không có header `Authorization`
- **THEN** server trả 401 và không tool nào chạy

#### Scenario: Trang web gọi tới
- **WHEN** một trang web trong trình duyệt gửi yêu cầu có `Origin: https://example.com` kèm token đúng
- **THEN** server trả 403

#### Scenario: Token giữ qua lần mở sau
- **WHEN** người dùng đóng app rồi mở lại với MCP Server vẫn bật
- **THEN** cấu hình client đã chép từ lần trước vẫn nối được

### Requirement: Hai mức quyền
Khi MCP Server bật, các tool `get_state`, `read_rows`, `search_rows`, `list_commands` và `app_logs` SHALL dùng được. Tool `run_command` SHALL chỉ chạy khi cài đặt Allow control cũng bật; khi nó tắt, `run_command` SHALL trả lỗi nói cần bật Allow control và SHALL NOT chạy gì. Tắt Allow control SHALL có hiệu lực với lời gọi kế tiếp. Các tool ngoài `run_command` SHALL NOT đổi tab, lựa chọn, Search, Filter, vị trí cuộn hay bất kỳ thứ gì người dùng đang xem.

#### Scenario: Chỉ đọc
- **WHEN** MCP Server bật, Allow control tắt, và agent gọi `run_command` với `id` "workspace.close_all_tabs"
- **THEN** tool trả lỗi "Allow control is off" và mọi tab vẫn mở

#### Scenario: Đọc không đổi màn hình
- **WHEN** người dùng đang gõ Search "timeout" ở Log Space "api-prod" và agent gọi `search_rows` với `query` "panic"
- **THEN** ô Search vẫn là "timeout", Matches và hàng đang chọn không đổi

### Requirement: get_state trả trạng thái của cửa sổ
Tool `get_state` SHALL trả: danh sách Log Space (id, tên, Static hay Live, các file với tên và đường dẫn, đã được tab nào đọc chưa), danh sách tab theo thứ tự và tab đang hiện, và với Log Space của tab đang hiện: số hàng, chữ Search và số Matches, hàng đang chọn, Follow và Pause (Live). Nó SHALL trả thêm dock và panel đang mở và thông báo đang hiện trên status bar. Khi tab đang hiện không phải tab log (Settings, Device), phần Log Space đang hiện SHALL vắng và loại trang SHALL được ghi.

#### Scenario: Một Log Space đang mở
- **WHEN** người dùng đang xem Log Space "api-prod" gồm `app.log` và `worker.log`, 120.000 hàng, đã gõ Search "timeout" có 42 Matches, và agent gọi `get_state`
- **THEN** kết quả có Log Space "api-prod" với hai file và đường dẫn của chúng, tab đang hiện trỏ tới nó, số hàng 120000, Search "timeout", 42 Matches

#### Scenario: Đang ở Settings
- **WHEN** tab đang hiện là Settings và agent gọi `get_state`
- **THEN** kết quả ghi trang đang hiện là Settings, vẫn liệt kê các Log Space và tab, và không có phần Log Space đang hiện

### Requirement: read_rows đọc hàng theo số
Tool `read_rows` SHALL nhận `space` (id, bỏ trống là Log Space của tab đang hiện), `from_row` (từ 0) và `count` (tối đa 500), và SHALL trả các hàng theo thứ tự của Log Space cùng `len` là số hàng của Log Space lúc đọc. Mỗi hàng SHALL có `row`, `time`, `level`, `tag`, `message`, `source` (tên Source File), `line` (số dòng trong file đó, từ 1) và `fields`. Tool SHALL đọc mọi hàng của Log Space, không theo Filter đang bật. `count` lớn hơn 500 SHALL bị cắt về 500. `from_row` ngoài phạm vi SHALL trả danh sách rỗng cùng `len`. Log Space không tồn tại, hoặc chưa được tab nào đọc, SHALL trả lỗi tool nói rõ lý do; tool SHALL NOT tự mở tab.

#### Scenario: Đọc một đoạn
- **WHEN** Log Space 7 có 120.000 hàng và agent gọi `read_rows` với `space` 7, `from_row` 1000, `count` 3
- **THEN** kết quả có ba hàng với `row` 1000, 1001, 1002, mỗi hàng có thời gian, mức, message, Source File và số dòng, và `len` 120000

#### Scenario: Filter đang bật
- **WHEN** người dùng đang lọc chỉ còn hàng ERROR và agent gọi `read_rows` từ hàng 0
- **THEN** kết quả gồm cả hàng INFO ở đầu Log Space

#### Scenario: Log Space chưa đọc
- **WHEN** Log Space 9 có trong sidebar nhưng chưa tab nào mở nó, và agent gọi `read_rows` với `space` 9
- **THEN** tool trả lỗi nói Log Space 9 chưa được mở, và không tab nào được mở thêm

#### Scenario: Không có tab log
- **WHEN** tab đang hiện là Settings và agent gọi `read_rows` không có `space`
- **THEN** tool trả lỗi nói không có Log Space nào đang hiện

### Requirement: search_rows tìm trong một Log Space
Tool `search_rows` SHALL nhận `space` (như `read_rows`), `query`, `regex` (mặc định tắt), `from_row` (mặc định 0) và `limit` (tối đa 200), tìm theo đúng cách Search của app tìm, và SHALL trả `total` là tổng số hàng khớp trong Log Space, cùng tối đa `limit` hàng khớp đầu tiên có số hàng từ `from_row` trở đi, theo dạng hàng của `read_rows`. Regex không hợp lệ SHALL trả lỗi tool kèm lý do. Lời tìm quá 30 giây SHALL dừng và trả lỗi. Tool SHALL NOT đổi Search của người dùng, và Search của người dùng SHALL NOT bị huỷ bởi lời gọi này.

#### Scenario: Tìm chữ
- **WHEN** Log Space 7 có 42 hàng chứa "timeout" và agent gọi `search_rows` với `query` "timeout", `limit` 10
- **THEN** kết quả có `total` 42 và 10 hàng khớp đầu tiên

#### Scenario: Đi tiếp
- **WHEN** hàng khớp thứ mười ở lần trước có `row` 5310 và agent gọi lại với `from_row` 5311
- **THEN** kết quả bắt đầu từ hàng khớp thứ mười một

#### Scenario: Regex sai
- **WHEN** agent gọi `search_rows` với `query` "(abc" và `regex` bật
- **THEN** tool trả lỗi nói biểu thức không hợp lệ và vì sao

### Requirement: list_commands liệt kê Command của Command Palette
Tool `list_commands` SHALL trả mọi Command trong registry của Command Palette lúc gọi, kể cả Command được thêm lúc chạy, mỗi Command với `id`, tên dạng "Nhóm: việc", Shortcut hiện tại, `on` (đúng/sai, chỉ với Command bật/tắt), và `runnable` cùng lý do khi không chạy được. Một Command SHALL có `runnable` sai khi Command Palette không liệt kê nó trên tab đang hiện, hoặc khi nó là Terminal Command.

#### Scenario: Command bật/tắt
- **WHEN** Right Sidebar đang mở và agent gọi `list_commands`
- **THEN** kết quả có `sidebar.toggle_right` với tên "Dock: Right Sidebar" và `on` đúng

#### Scenario: Command chỉ dùng trên tab log
- **WHEN** tab đang hiện là Settings và agent gọi `list_commands`
- **THEN** `navigate.next_error` có `runnable` sai với lý do cần một tab Log Space

#### Scenario: Terminal Command
- **WHEN** Project có Terminal Command `/restart` và agent gọi `list_commands`
- **THEN** Command đó có trong danh sách với `runnable` sai và lý do Terminal Command không chạy được qua MCP

### Requirement: run_command chạy một Command theo id
Khi Allow control bật, tool `run_command` SHALL chạy Command có `id` đã cho đúng như khi người dùng chạy nó bằng Shortcut, và SHALL trả `on` sau khi chạy (với Command bật/tắt) cùng thông báo status bar mới nếu có. Nó SHALL NOT mở hay đóng Command Palette và SHALL NOT đổi danh sách Recently used. `id` không có SHALL trả lỗi. Command có `runnable` sai trong `list_commands` SHALL bị từ chối với cùng lý do và SHALL NOT chạy. Terminal Command SHALL luôn bị từ chối.

#### Scenario: Bật một dock
- **WHEN** Allow control bật, Right Sidebar đang đóng, và agent gọi `run_command` với `id` "sidebar.toggle_right"
- **THEN** Right Sidebar mở và kết quả có `on` đúng

#### Scenario: Đi tới lỗi kế tiếp
- **WHEN** người dùng đang ở hàng 100 của Log Space có hàng ERROR kế tiếp là 250, và agent gọi `run_command` với `id` "navigate.next_error"
- **THEN** hàng 250 được chọn và hiện trong Main View, và `get_state` sau đó ghi hàng đang chọn là 250

#### Scenario: Recently used không đổi
- **WHEN** agent chạy "theme.select" qua `run_command` rồi người dùng mở Command Palette
- **THEN** nhóm Recently used giống như trước lời gọi

#### Scenario: Terminal Command bị từ chối
- **WHEN** Allow control bật và agent gọi `run_command` với `id` của Terminal Command `/restart`
- **THEN** tool trả lỗi và không lệnh nào chạy trên Device

#### Scenario: id lạ
- **WHEN** agent gọi `run_command` với `id` "nope.nothing"
- **THEN** tool trả lỗi nói không có Command đó

### Requirement: app_logs trả log của chính app
App SHALL giữ trong bộ nhớ 2.000 dòng log gần nhất của chính nó, dù MCP Server bật hay tắt, và vẫn ghi log ra stderr như trước. Tool `app_logs` SHALL nhận `level` tối thiểu (mặc định info), `module` (tiền tố tên module), `after` (số thứ tự) và `limit` (tối đa 500), và SHALL trả các dòng khớp theo thứ tự thời gian, mỗi dòng có số thứ tự tăng dần, thời gian, mức, module và nội dung. App SHALL ghi log khi mở và gỡ Log Space, khi đọc xong một file, khi Device nối, rớt hoặc lỗi, khi một Terminal Command chạy xong, khi MCP Server bật hoặc tắt, và mỗi lời gọi tool. Dòng log SHALL NOT chứa nội dung của log người dùng mở, mật khẩu hay token.

#### Scenario: Xem chuyện vừa xảy ra
- **WHEN** người dùng mở `app.log` (120.000 dòng) rồi agent gọi `app_logs`
- **THEN** kết quả có một dòng mức info ghi việc mở Log Space và một dòng ghi đọc xong `app.log` với số dòng và thời gian đọc

#### Scenario: Đọc tiếp phần mới
- **WHEN** dòng cuối lần trước có số thứ tự 318 và agent gọi `app_logs` với `after` 318
- **THEN** kết quả chỉ gồm các dòng có số thứ tự lớn hơn 318

#### Scenario: Chỉ lỗi
- **WHEN** một Device rớt kết nối và agent gọi `app_logs` với `level` warn
- **THEN** kết quả có dòng ghi Device nào rớt và vì sao, và không có dòng mức info

### Requirement: Tool không làm khựng app
Việc đọc hàng và quét tìm của tool SHALL chạy ngoài luồng UI. Một lời gọi tool SHALL NOT làm Main View ngừng cuộn hay ngừng nhận phím. Lời gọi cần luồng UI mà không được phục vụ trong 5 giây SHALL trả lỗi thay vì treo client.

#### Scenario: Tìm trên file lớn trong khi cuộn
- **WHEN** agent gọi `search_rows` trên Log Space 2 triệu hàng trong khi người dùng đang cuộn Main View
- **THEN** Main View vẫn cuộn, và tool trả kết quả khi quét xong

### Requirement: get_state cho biết Row Order
`get_state` SHALL ghi Row Order của mỗi Log Space đang mở (`received`, `time`, `file` hoặc `auto`), để agent biết các hàng `read_rows` trả về có theo thứ tự thời gian hay không.

#### Scenario: Live Log Space ở Received
- **WHEN** agent gọi `get_state` lúc Live Log Space "api-prod" đang ở Received
- **THEN** mục của "api-prod" có `row_order: "received"`
