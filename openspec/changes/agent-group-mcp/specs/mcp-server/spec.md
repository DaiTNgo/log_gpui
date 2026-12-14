## REMOVED Requirements

### Requirement: Hai mức quyền
**Reason**: Thay bằng ba mức quyền (ADR-0025): thêm Allow devices, và các tool đọc nay nhận `target`.
**Migration**: Xem "Ba mức quyền". Client gọi `run_command` phải thêm `target`.

## ADDED Requirements

### Requirement: Ba mức quyền
MCP Server SHALL có ba mức quyền, mỗi mức là một công tắc ở Settings › Agents:
- Đọc (MCP Server bật): `get_state`, `list_tabs`, `read_rows`, `search_rows`, `list_commands`, `app_logs`. Các tool này SHALL NOT đổi tab, lựa chọn, Search, Filter, vị trí cuộn hay bất kỳ thứ gì của người dùng hoặc của Agent Tab.
- Allow control: `open_group`, `open_tab`, `close_tab`, và `run_command` với mọi Command trừ loại cần Allow devices.
- Allow devices: kết nối và ngắt Device, Transfer, Terminal Command, và mở Live Log Space nghe trên một Device, chỉ trên Device có ô "Agents may use this Device".

Lời gọi thiếu mức quyền SHALL trả lỗi nói công tắc nào cần bật và SHALL NOT chạy gì. Tắt một công tắc SHALL có hiệu lực với lời gọi kế tiếp. Trong phạm vi công tắc đang bật, MCP Server SHALL NOT từ chối một Command vì nó thuộc cả cửa sổ, đổi Settings, Theme, Keymap, hay đổi dữ liệu của Log Space người dùng đang mở.

#### Scenario: Chỉ đọc
- **WHEN** MCP Server bật, Allow control tắt, và agent gọi `run_command` với `id` "workspace.close_all_tabs"
- **THEN** tool trả lỗi nói cần bật Allow control và mọi tab vẫn mở

#### Scenario: Đọc không đổi màn hình
- **WHEN** người dùng đang gõ Search "timeout" ở Log Space "api-prod" và agent gọi `search_rows` với `query` "panic"
- **THEN** ô Search vẫn là "timeout", Matches và hàng đang chọn không đổi

#### Scenario: Command của cả cửa sổ
- **WHEN** Allow control bật và agent gọi `run_command` với `id` "sidebar.toggle_right" và `target` "user"
- **THEN** Right Sidebar đổi trạng thái

#### Scenario: Thiếu Allow devices
- **WHEN** Allow control bật, Allow devices tắt, và agent gọi `run_command` với một Terminal Command
- **THEN** tool trả lỗi nói cần bật Allow devices và không lệnh nào chạy trên Device

### Requirement: Agent không tự cấp quyền
MCP Server SHALL NOT cho đổi công tắc MCP Server, Allow control, Allow devices, Port, hay ô "Agents may use this Device" của một Device, qua bất kỳ tool hay Command nào. Lời gọi như vậy SHALL trả lỗi nói chỉ người dùng đổi được trong app.

#### Scenario: Agent bật Allow devices
- **WHEN** Allow control bật, Allow devices tắt, và agent chạy Command đổi cài đặt với tham số bật Allow devices
- **THEN** tool trả lỗi, và Allow devices vẫn tắt

### Requirement: Lời gọi có thay đổi phải ghi đích
`run_command` và `close_tab` SHALL đòi `target`: mã của một Agent Tab, hoặc `user` cho tab người dùng đang xem. Thiếu `target` SHALL trả lỗi nói hai dạng hợp lệ và SHALL NOT chạy gì. `target` là Agent Tab của nhóm khác với `group` đã gửi SHALL bị từ chối. Với `target` là Agent Tab, lời gọi SHALL tác động lên view đó dù nó có đang hiện hay không, và SHALL NOT đổi tab đang hiện trừ khi Follow agent của nhóm đang bật. Với `target` "user", lời gọi SHALL tác động như khi người dùng tự làm trên tab đang hiện.

#### Scenario: Thiếu đích
- **WHEN** agent gọi `run_command` với `id` "navigate.next_error" và không có `target`
- **THEN** tool trả lỗi nói cần `target` là mã Agent Tab hoặc "user", và hàng đang chọn của mọi tab không đổi

#### Scenario: Đích là Agent Tab
- **WHEN** người dùng đang xem "worker" và agent gọi `run_command` "navigate.next_error" với `target` là Agent Tab trên "api-prod"
- **THEN** hàng đang chọn của Agent Tab đổi, và tab "worker" vẫn hiện như cũ

#### Scenario: Đích là user
- **WHEN** người dùng đang xem "api-prod" ở hàng 100 và agent gọi `run_command` "navigate.next_error" với `target` "user"
- **THEN** Main View của người dùng tới hàng ERROR kế tiếp

### Requirement: open_group mở Agent Group
Tool `open_group` SHALL nhận `name` tuỳ chọn (tên của client, ví dụ "Claude Code"; thiếu thì là "Agent"), tạo một Agent Group mang tên đó và trả `group` là mã nhóm. Các tool `open_tab`, `list_tabs`, `close_tab` và `run_command` với đích là Agent Tab SHALL nhận `group`. Mã nhóm SHALL dùng được qua các kết nối khác nhau cho tới khi nhóm đóng. Mã không còn nhóm SHALL trả lỗi nói nhóm đã đóng.

#### Scenario: Mở nhóm
- **WHEN** một client gọi `open_group` với `name` "Claude Code"
- **THEN** kết quả có `group`, và thanh tab có chip "Claude Code" chưa có tab nào

#### Scenario: Nhóm thứ năm
- **WHEN** đã có 4 Agent Group và một client gọi `open_group`
- **THEN** tool trả lỗi nói đã có 4 nhóm và người dùng cần đóng bớt

### Requirement: open_tab, list_tabs và close_tab
Tool `open_tab` SHALL nhận `group` và một trong hai: `space` (id của Log Space có sẵn, kèm `file` tuỳ chọn cho File View) hoặc `paths` (đường dẫn file hay thư mục trên máy này, kèm `kind` static hoặc live và `name` tuỳ chọn), mở một Agent Tab trong nhóm, và trả mã tab cùng số hàng. Với `paths`, tool SHALL tạo Log Space mới như khi người dùng mở các file đó. Tool SHALL NOT đổi tab đang hiện trừ khi Follow agent đang bật. Tool `list_tabs` SHALL trả các Agent Tab của `group` theo thứ tự, mỗi tab với mã, Log Space, file và số hàng. Tool `close_tab` SHALL đóng Agent Tab hoặc, với `target` "user", tab người dùng đang xem.

#### Scenario: Mở trên Log Space đang có
- **WHEN** người dùng đang mở "api-prod" (120.000 hàng) và agent gọi `open_tab` với `space` của nó
- **THEN** kết quả có mã tab và `rows` 120000, và app không đọc lại file

#### Scenario: Mở file mới
- **WHEN** agent gọi `open_tab` với `paths` `["/tmp/trace/gw.log"]`
- **THEN** một Static Log Space "gw.log" được tạo, một Agent Tab mở trên nó, và tab đang hiện của người dùng không đổi

#### Scenario: File không có
- **WHEN** agent gọi `open_tab` với `paths` `["/tmp/none.log"]` không tồn tại
- **THEN** tool trả lỗi nói file không có, và không Log Space hay tab nào được tạo

### Requirement: Tool chờ tới khi việc xong
Lời gọi bắt đầu một việc chạy lâu (đọc file khi mở tab, kết nối Device, Transfer, Terminal Command, Load more) SHALL trả về khi việc đó xong hoặc lỗi, không trả về lúc mới bắt đầu. Kết quả SHALL ghi việc đã xong ra sao (số hàng đã đọc, Device đã nối, mã thoát của lệnh). Việc quá `timeout_s` (mặc định 120, tối đa 600) SHALL trả lỗi nói việc vẫn đang chạy và cách xem tiếp bằng `get_state`; việc đó SHALL NOT bị huỷ. Trong lúc chờ, app SHALL vẫn nhận phím và cuộn được.

#### Scenario: Mở file lớn
- **WHEN** agent gọi `open_tab` với một file 2 triệu dòng
- **THEN** tool trả về sau khi đọc xong, với `rows` là số hàng đã đọc

#### Scenario: Quá thời gian
- **WHEN** agent kết nối một Device không trả lời với `timeout_s` 10
- **THEN** sau 10 giây tool trả lỗi nói Device vẫn đang kết nối, và `get_state` sau đó ghi trạng thái của Device

### Requirement: Command hỏi người dùng phải khai báo tham số
Mỗi Command mà khi chạy bằng Shortcut sẽ mở hộp thoại, picker hay ô nhập SHALL khai báo các tham số nó cần (tên, kiểu, bắt buộc hay không, mô tả). Qua `run_command`, Command đó SHALL chạy thẳng với `args` và SHALL NOT mở hộp thoại; thiếu tham số bắt buộc SHALL trả lỗi liệt kê tham số thiếu. Các việc người dùng làm được trên view mà chưa là Command (đặt Search Expression, đặt và xoá Filter và Time Range, ẩn hiện cột, tới một hàng, chọn dòng, tạo Bookmark trên các hàng, tô và gỡ Marker, thêm và sửa Highlight Rule, Focus Find và Find Filter, đổi một cài đặt, đổi tên và thêm bớt file của Log Space, thêm và sửa Device, áp Log Format) SHALL có Command với tham số.

#### Scenario: Go to Time
- **WHEN** agent gọi `run_command` "navigate.go_to_time" với `args` `{"time": "10:00:07"}` và `target` là một Agent Tab
- **THEN** hàng đang chọn của Agent Tab là hàng đầu tiên từ 10:00:07, và không hộp thoại nào mở

#### Scenario: Thiếu tham số
- **WHEN** agent gọi `run_command` "navigate.go_to_time" không có `args`
- **THEN** tool trả lỗi nói thiếu `time`, và không hộp thoại nào mở

#### Scenario: Đặt Filter
- **WHEN** agent gọi Command đặt Filter với `args` `{"column": "level", "show": ["ERROR"]}` trên một Agent Tab
- **THEN** `get_state` của tab đó ghi Filter `level` hiện `ERROR`

#### Scenario: Command mới thiếu khai báo
- **WHEN** một Command mở hộp thoại được thêm vào registry mà không khai báo tham số
- **THEN** bộ test của app báo lỗi nêu `id` của Command đó

### Requirement: Không có lệnh shell tự do trên Device
Qua MCP Server, việc chạy lệnh trên Device SHALL chỉ là chạy một Terminal Command theo tên, với tham số của nó. MCP Server SHALL NOT có tool hay Command nào nhận một dòng shell do agent viết, và SHALL NOT cho gõ vào Device Shell hay Terminal.

#### Scenario: Chạy Terminal Command đã đặt tên
- **WHEN** Allow devices bật, Device "test-gw" được cho agent dùng, Project có Terminal Command `/restart`, và agent chạy nó với tham số "api" trên "test-gw"
- **THEN** lệnh chạy trên "test-gw", và kết quả có output cùng mã thoát

#### Scenario: Không có đường gõ shell
- **WHEN** agent gọi `list_commands`
- **THEN** không Command nào có tham số là một dòng shell tự do

## MODIFIED Requirements

### Requirement: MCP Server tắt theo mặc định và chỉ nghe trên máy này
Hệ thống SHALL có một MCP Server chạy trong app, tắt theo mặc định. Khi cài đặt MCP Server bật, server SHALL nghe HTTP tại `http://127.0.0.1:<Port>/mcp` và SHALL NOT nghe trên địa chỉ nào khác. Bật hay tắt cài đặt SHALL có hiệu lực ngay, không cần khởi động lại app. Nếu cổng đang bị chiếm, server SHALL NOT chạy, status bar SHALL báo một lần, và phần còn lại của app SHALL chạy bình thường.

#### Scenario: Mặc định tắt
- **WHEN** người dùng mở app lần đầu
- **THEN** không có cổng nào được mở, và nối tới `127.0.0.1:47821` bị từ chối

#### Scenario: Bật trong Settings
- **WHEN** người dùng bật MCP Server ở Settings › Agents với Port 47821
- **THEN** một client MCP có token đúng nối được tới `http://127.0.0.1:47821/mcp` và thấy mười tool: `get_state`, `list_tabs`, `read_rows`, `search_rows`, `list_commands`, `app_logs`, `open_group`, `open_tab`, `close_tab`, `run_command`

#### Scenario: Cổng bị chiếm
- **WHEN** người dùng bật MCP Server trong khi một chương trình khác đang nghe cổng 47821
- **THEN** status bar báo không mở được cổng 47821, trang Agents ghi lý do, và Log Space đang xem vẫn cuộn và tìm được

### Requirement: get_state trả trạng thái của cửa sổ
Tool `get_state` SHALL trả: danh sách Log Space (id, tên, Static hay Live, các file với tên và đường dẫn, đã được tab nào đọc chưa, có phải agent tạo không), danh sách tab của người dùng theo thứ tự và tab đang hiện, các Agent Group với Agent Tab của chúng, dock và panel đang mở, thông báo đang hiện trên status bar, các Device (tên, Connection Type, trạng thái kết nối, có cho agent dùng không), và ba công tắc quyền. Nó SHALL nhận `target` tuỳ chọn (mã Agent Tab hoặc "user", mặc định "user") và với view đó SHALL trả: số hàng, số hàng qua Filter, chữ Search với Regex và số Matches, Filter (mỗi cột với các giá trị Show và Hide) và Time Range, cột đang hiện và đang ẩn, hàng đang chọn, các Focus Tab với Focus Find và Find Filter, Follow và Pause (Live). Nó SHALL nhận `include` tuỳ chọn để trả thêm các phần lớn: `bookmarks` (các danh sách Bookmarks với dòng của chúng và nguồn), `highlight_rules`, `settings` (mọi cài đặt với giá trị hiện tại), `log_formats`. Khi đích là "user" và tab đang hiện không phải tab log (Settings, Device), phần view SHALL vắng và loại trang SHALL được ghi. Giá trị của Sign-in Prompt, mật khẩu và token SHALL NOT xuất hiện trong kết quả.

#### Scenario: Một Log Space đang mở
- **WHEN** người dùng đang xem Log Space "api-prod" gồm `app.log` và `worker.log`, 120.000 hàng, đã gõ Search "timeout" có 42 Matches, và agent gọi `get_state`
- **THEN** kết quả có Log Space "api-prod" với hai file và đường dẫn của chúng, tab đang hiện trỏ tới nó, số hàng 120000, Search "timeout", 42 Matches

#### Scenario: Đang ở Settings
- **WHEN** tab đang hiện là Settings và agent gọi `get_state`
- **THEN** kết quả ghi trang đang hiện là Settings, vẫn liệt kê các Log Space và tab, và không có phần view

#### Scenario: Trạng thái của Agent Tab
- **WHEN** Agent Tab trên "api-prod" có Filter `level` hiện `ERROR` còn 310 hàng, và agent gọi `get_state` với `target` là tab đó
- **THEN** kết quả ghi Filter `level` hiện `ERROR` và số hàng qua Filter 310, dù người dùng đang xem tab khác

#### Scenario: Bookmark
- **WHEN** Log Space có một danh sách Bookmarks ba thẻ và agent gọi `get_state` với `include` `["bookmarks"]`
- **THEN** kết quả có danh sách đó với ba thẻ, mỗi thẻ ghi các hàng của nó và ai tạo

### Requirement: read_rows đọc hàng theo số
Tool `read_rows` SHALL nhận `space` (id) hoặc `target` (mã Agent Tab hoặc "user"; bỏ trống cả hai là tab người dùng đang xem), `from_row` (từ 0), `count` (tối đa 500) và `filtered` (mặc định tắt), và SHALL trả các hàng theo thứ tự của Log Space cùng `len` là số hàng của Log Space lúc đọc. Mỗi hàng SHALL có `row`, `time`, `level`, `tag`, `message`, `source` (tên Source File), `line` (số dòng trong file đó, từ 1) và `fields`. Khi `filtered` tắt, tool SHALL đọc mọi hàng của Log Space, không theo Filter. Khi `filtered` bật (cần `target`), tool SHALL chỉ trả các hàng qua Filter và Time Range của view đó, bắt đầu từ hàng đầu tiên có số từ `from_row` trở đi, và SHALL trả thêm `passing` là số hàng qua Filter. `count` lớn hơn 500 SHALL bị cắt về 500. `from_row` ngoài phạm vi SHALL trả danh sách rỗng cùng `len`. Log Space không tồn tại, hoặc chưa được tab nào đọc, SHALL trả lỗi tool nói rõ lý do; tool SHALL NOT tự mở tab.

#### Scenario: Đọc một đoạn
- **WHEN** Log Space 7 có 120.000 hàng và agent gọi `read_rows` với `space` 7, `from_row` 1000, `count` 3
- **THEN** kết quả có ba hàng với `row` 1000, 1001, 1002, mỗi hàng có thời gian, mức, message, Source File và số dòng, và `len` 120000

#### Scenario: Filter đang bật
- **WHEN** người dùng đang lọc chỉ còn hàng ERROR và agent gọi `read_rows` từ hàng 0
- **THEN** kết quả gồm cả hàng INFO ở đầu Log Space

#### Scenario: Đọc theo Filter của Agent Tab
- **WHEN** Agent Tab có Filter `level` hiện `ERROR`, các hàng ERROR đầu tiên là 3 và 6, và agent gọi `read_rows` với `target` là tab đó, `filtered` bật, `count` 2
- **THEN** kết quả có hai hàng với `row` 3 và 6, và `passing` là tổng số hàng ERROR

#### Scenario: Log Space chưa đọc
- **WHEN** Log Space 9 có trong sidebar nhưng chưa tab nào mở nó, và agent gọi `read_rows` với `space` 9
- **THEN** tool trả lỗi nói Log Space 9 chưa được mở và có thể mở bằng `open_tab`, và không tab nào được mở thêm

#### Scenario: Không có tab log
- **WHEN** tab đang hiện là Settings và agent gọi `read_rows` không có `space` lẫn `target`
- **THEN** tool trả lỗi nói không có Log Space nào đang hiện

### Requirement: search_rows tìm trong một Log Space
Tool `search_rows` SHALL nhận `space` hoặc `target` (như `read_rows`), `query`, `regex` (mặc định tắt), `from_row` (mặc định 0), `limit` (tối đa 200) và `filtered` (mặc định tắt), tìm theo đúng cách Search của app tìm, và SHALL trả `total` là tổng số hàng khớp, cùng tối đa `limit` hàng khớp đầu tiên có số hàng từ `from_row` trở đi, theo dạng hàng của `read_rows`. Khi `filtered` bật (cần `target`), tool SHALL chỉ tìm trong các hàng qua Filter và Time Range của view đó. Regex không hợp lệ SHALL trả lỗi tool kèm lý do. Lời tìm quá 30 giây SHALL dừng và trả lỗi. Tool SHALL NOT đổi Search của người dùng hay của Agent Tab, và SHALL NOT huỷ lượt Search đang chạy của view nào.

#### Scenario: Tìm chữ
- **WHEN** Log Space 7 có 42 hàng chứa "timeout" và agent gọi `search_rows` với `query` "timeout", `limit` 10
- **THEN** kết quả có `total` 42 và 10 hàng khớp đầu tiên

#### Scenario: Đi tiếp
- **WHEN** hàng khớp thứ mười ở lần trước có `row` 5310 và agent gọi lại với `from_row` 5311
- **THEN** kết quả bắt đầu từ hàng khớp thứ mười một

#### Scenario: Regex sai
- **WHEN** agent gọi `search_rows` với `query` "(abc" và `regex` bật
- **THEN** tool trả lỗi nói biểu thức không hợp lệ và vì sao

#### Scenario: Tìm trong hàng đã lọc
- **WHEN** Agent Tab có Filter `level` hiện `ERROR`, Log Space có 42 hàng chứa "timeout" trong đó 5 hàng là ERROR, và agent gọi `search_rows` với `target` là tab đó, `query` "timeout", `filtered` bật
- **THEN** kết quả có `total` 5

### Requirement: list_commands liệt kê Command của Command Palette
Tool `list_commands` SHALL trả mọi Command trong registry của Command Palette lúc gọi, kể cả Command được thêm lúc chạy và Command chỉ có qua MCP, mỗi Command với `id`, tên dạng "Nhóm: việc", Shortcut hiện tại, `on` (đúng/sai, chỉ với Command bật/tắt), `args` (schema các tham số nó nhận, vắng khi không có), `needs` (mức quyền: control hoặc devices), và `runnable` cùng lý do khi không chạy được. Tool SHALL nhận `target` tuỳ chọn (mặc định "user"); `on` và `runnable` SHALL được tính cho view đó. Một Command SHALL có `runnable` sai khi nó không dùng được trên loại tab của đích, hoặc khi mức quyền nó cần đang tắt.

#### Scenario: Command bật/tắt
- **WHEN** Right Sidebar đang mở và agent gọi `list_commands`
- **THEN** kết quả có `sidebar.toggle_right` với tên "Dock: Right Sidebar" và `on` đúng

#### Scenario: Command chỉ dùng trên tab log
- **WHEN** tab đang hiện là Settings và agent gọi `list_commands`
- **THEN** `navigate.next_error` có `runnable` sai với lý do cần một tab Log Space

#### Scenario: Cùng Command, đích là Agent Tab
- **WHEN** tab đang hiện là Settings và agent gọi `list_commands` với `target` là một Agent Tab
- **THEN** `navigate.next_error` có `runnable` đúng

#### Scenario: Command có tham số
- **WHEN** agent gọi `list_commands`
- **THEN** `navigate.go_to_time` có `args` ghi tham số `time` là bắt buộc

#### Scenario: Terminal Command khi Allow devices tắt
- **WHEN** Project có Terminal Command `/restart`, Allow devices tắt, và agent gọi `list_commands`
- **THEN** Command đó có `needs` "devices" và `runnable` sai với lý do cần bật Allow devices

### Requirement: run_command chạy một Command theo id
Tool `run_command` SHALL nhận `id`, `target`, `args` tuỳ chọn, và `group` khi đích là Agent Tab. Khi mức quyền Command cần đang bật, nó SHALL chạy Command đó trên view của đích đúng như khi người dùng chạy bằng Shortcut trên view đó, với `args` thay cho mọi hộp thoại, và SHALL trả `on` sau khi chạy (với Command bật/tắt), kết quả của việc đã làm (ví dụ hàng đang chọn mới, số hàng qua Filter), cùng thông báo status bar mới nếu có. Nó SHALL NOT mở hay đóng Command Palette và SHALL NOT đổi danh sách Recently used. `id` không có SHALL trả lỗi. `args` có tham số lạ hoặc sai kiểu SHALL trả lỗi nêu tham số đó và SHALL NOT chạy gì. Command có `runnable` sai trong `list_commands` cho đích đó SHALL bị từ chối với cùng lý do và SHALL NOT chạy. Terminal Command SHALL chạy được khi Allow devices bật và Device được cho agent dùng, và SHALL trả output cùng mã thoát.

#### Scenario: Bật một dock
- **WHEN** Allow control bật, Right Sidebar đang đóng, và agent gọi `run_command` với `id` "sidebar.toggle_right" và `target` "user"
- **THEN** Right Sidebar mở và kết quả có `on` đúng

#### Scenario: Đi tới lỗi kế tiếp
- **WHEN** người dùng đang ở hàng 100 của Log Space có hàng ERROR kế tiếp là 250, và agent gọi `run_command` với `id` "navigate.next_error" và `target` "user"
- **THEN** hàng 250 được chọn và hiện trong Main View, và kết quả ghi hàng đang chọn là 250

#### Scenario: Recently used không đổi
- **WHEN** agent chạy "theme.select" qua `run_command` với `args` tên một theme, rồi người dùng mở Command Palette
- **THEN** theme đã đổi, và nhóm Recently used giống như trước lời gọi

#### Scenario: Terminal Command trên Device được phép
- **WHEN** Allow devices bật, "test-gw" được cho agent dùng, và agent gọi `run_command` với `id` của Terminal Command `/restart` trên "test-gw"
- **THEN** lệnh chạy trên "test-gw" và kết quả có output cùng mã thoát

#### Scenario: Terminal Command trên Device chưa được phép
- **WHEN** Allow devices bật, "prod-2" chưa được cho agent dùng, và agent gọi `run_command` với `id` của Terminal Command `/restart` trên "prod-2"
- **THEN** tool trả lỗi nói "prod-2" chưa được cho agent dùng, và không lệnh nào chạy

#### Scenario: Tham số sai
- **WHEN** agent gọi `run_command` "navigate.go_to_time" với `args` `{"when": "10:00"}`
- **THEN** tool trả lỗi nói không có tham số `when` và thiếu `time`

#### Scenario: id lạ
- **WHEN** agent gọi `run_command` với `id` "nope.nothing"
- **THEN** tool trả lỗi nói không có Command đó
