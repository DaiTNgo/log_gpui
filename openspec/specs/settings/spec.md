# settings Specification

## Purpose
Settings: nơi chỉnh mọi cài đặt chung cho cả app, mở thành một tab trong cửa sổ (kiểu Zed) thay vì cửa sổ riêng. Spec này chỉ quy định cách Settings được mở, sắp xếp, áp dụng và tìm; mỗi cài đặt vẫn do spec của tính năng đó quy định giá trị và tác dụng (Search Highlight ở log-search, Live Window ở live-log, Warm Tab Budget ở memory-budget, v.v.).
## Requirements
### Requirement: Mở Settings thành một tab
Hệ thống SHALL mở Settings thành tab "Settings" ở vùng giữa của cửa sổ, cạnh các tab Log Space và tab Device, bằng nút bánh răng trên title bar hoặc phím ⌘,. Nếu tab Settings đã mở, hệ thống SHALL chuyển tới nó và SHALL NOT mở tab thứ hai. Đóng tab Settings SHALL NOT bỏ hay hoàn tác thay đổi nào.

#### Scenario: Mở bằng phím
- **WHEN** người dùng đang xem Log Space "api-prod" và nhấn ⌘,
- **THEN** tab "Settings" mở ở vùng giữa và tab "api-prod" vẫn còn trên thanh tab

#### Scenario: Đã mở rồi
- **WHEN** tab Settings đang mở nhưng người dùng đang ở tab "api-prod", và bấm bánh răng
- **THEN** hệ thống chuyển tới tab Settings có sẵn, không có tab Settings thứ hai

### Requirement: Các trang của Settings
Settings SHALL có một cột trái liệt kê các trang theo thứ tự: Appearance, Log view, Live & remote, Memory, Agents, Keymap, Log Formats, Plugins, Terminal commands. Appearance SHALL chứa Theme. Log view SHALL chứa Search Highlight, Syntax Color, Value Colors, Source Column và Density. Live & remote SHALL chứa Live Window, Load More Step, Full Read Limit, số file tối đa một Live Glob đọc cùng lúc và nhịp quét của Live Glob. Memory SHALL chứa Warm Tab Budget. Agents SHALL chứa MCP Server, Allow control và Port. Mỗi cài đặt SHALL hiện tên, nơi nó áp dụng khi cần, một câu giải thích, và một điều khiển: công tắc cho bật/tắt, ô số kèm đơn vị cho số, nhóm nút chọn một cho lựa chọn, danh sách chọn cho Theme. Density SHALL mặc định là Comfortable và SHALL là cùng một cài đặt với lệnh density trong Command Palette. Theme SHALL là cùng một cài đặt với lệnh "Theme: Select" trong Command Palette.

#### Scenario: Đơn vị đi kèm số
- **WHEN** người dùng mở trang Live & remote
- **THEN** Live Window hiện "100,000" kèm "lines", và Warm Tab Budget không có ở trang này mà ở trang Memory với đơn vị "MB"

#### Scenario: Density ở hai nơi
- **WHEN** người dùng chọn Compact bằng Command Palette rồi mở Settings › Log view
- **THEN** Density hiện Compact và có dấu đã đổi

#### Scenario: Theme ở hai nơi
- **WHEN** người dùng chọn "Gruvbox Dark" bằng "Theme: Select" rồi mở Settings › Appearance
- **THEN** Theme hiện "Gruvbox Dark" và có dấu đã đổi; bấm ↺ đưa app về "log_nsh Light"

#### Scenario: Trang Agents
- **WHEN** người dùng mở Settings › Agents lần đầu
- **THEN** MCP Server và Allow control đều tắt, Port hiện 47821, và không cài đặt nào có dấu đã đổi

#### Scenario: Trang Plugins sau Log Formats
- **WHEN** người dùng mở Settings
- **THEN** cột trái có trang Plugins ngay sau Log Formats và trước Terminal commands

### Requirement: Đổi là áp dụng ngay, có dấu và nút về mặc định
Thay đổi trong Settings SHALL áp dụng ngay, không có nút Save, và SHALL được giữ qua các lần khởi động lại. Ô số SHALL áp dụng khi người dùng rời ô hoặc nhấn Enter; giá trị không hợp lệ SHALL NOT được áp dụng và ô SHALL báo lỗi tại chỗ. Mỗi cài đặt có giá trị khác mặc định SHALL có một chấm xanh và nút ↺ để trả về mặc định; trang có ít nhất một cài đặt như vậy SHALL có chấm xanh ở cột trái.

#### Scenario: Trả về mặc định
- **WHEN** Live Window đang là 200.000 và người dùng bấm ↺ của nó
- **THEN** Live Window thành 100.000, chấm xanh và nút ↺ của dòng biến mất

#### Scenario: Giá trị không hợp lệ
- **WHEN** người dùng gõ "abc" vào Load More Step rồi nhấn Enter
- **THEN** Load More Step giữ giá trị cũ và ô báo lỗi ngay tại chỗ

### Requirement: Tìm trong Settings
Ô "Search settings" ở đầu cột trái SHALL tìm trên mọi trang có cài đặt, theo tên, câu giải thích và nơi áp dụng, không phân biệt hoa thường. Khi ô có chữ, vùng bên phải SHALL liệt kê mọi cài đặt khớp, mỗi cài đặt ghi tên trang của nó, và vẫn chỉnh được ngay tại đó. Khi không có cài đặt nào khớp, hệ thống SHALL nói rõ là không có và gợi ý tìm lệnh ở trang Keymap.

#### Scenario: Tìm "window"
- **WHEN** người dùng gõ "window" vào Search settings
- **THEN** danh sách có Live Window, ghi trang "Live & remote", và công tắc hay ô số của nó chỉnh được ngay

### Requirement: Trang Keymap
Trang Keymap SHALL liệt kê mọi Command của Command Palette và mọi Terminal Command, mỗi dòng có tên, id, các Shortcut, và nguồn (Default hoặc User). Bấm một dòng SHALL chờ người dùng nhấn Shortcut mới; Esc SHALL huỷ. Shortcut mới SHALL theo luật của Keymap: Shortcut đang thuộc Command khác SHALL được chuyển sang, và Command mất Shortcut SHALL hiện việc đó trên dòng của nó; Fixed Keys SHALL NOT được nhận. Trang SHALL có ô tìm theo tên lệnh hoặc theo phím nhấn, và nút "Only changed" để chỉ hiện lệnh có nguồn User.

#### Scenario: Chuyển Shortcut
- **WHEN** người dùng gán ⌥⌘R cho "Go to time" trong khi ⌥⌘R đang thuộc "Search: Regex"
- **THEN** "Go to time" có ⌥⌘R với nguồn User, và dòng "Search: Regex" hiện là nó không còn ⌥⌘R

#### Scenario: Fixed Key
- **WHEN** người dùng nhấn ⌘1 khi đang gán phím cho một lệnh
- **THEN** phím không được nhận và trang báo ⌘1 là Fixed Key

### Requirement: Trang Log Formats
Trang Log Formats SHALL liệt kê mọi Log Format, mỗi mục có tên, template, glob tên file mà nó tự áp, và nơi đang dùng (Log Space hay số file đang mở), kèm nhãn "built-in" cho Log Format có sẵn. Mỗi mục SHALL có nút Edit… mở trình sửa Log Format, và trang SHALL có nút "+ New Log Format". Log Format built-in SHALL NOT bị xoá.

#### Scenario: Log Format đang dùng
- **WHEN** Log Space "api-prod" dùng Log Format "Spring Boot"
- **THEN** mục "Spring Boot" ghi đang dùng bởi api-prod

### Requirement: Trang Terminal commands
Trang Terminal commands SHALL liệt kê Terminal Command thành ba nhóm theo thứ tự: Built in (`/launch`, `/bookmark`, `/clear`, `/help`), của người dùng (giữ cùng app, có ở mọi Project), và của Project từ `.logviewer/commands.toml`; mỗi lệnh có tên, việc nó làm, nội dung chạy, các Connection Type chạy được và Shortcut. Lệnh trùng tên ở nhóm sau SHALL che lệnh ở nhóm trước, và lệnh bị che SHALL được ghi là bị che bởi nhóm nào. Nhóm của người dùng SHALL có nút "+ New command" và nút mở file của nó; nhóm của Project SHALL có nút mở `.logviewer/commands.toml`; cả hai SHALL cập nhật khi file của chúng đổi. Shortcut của Terminal Command SHALL nằm chung một Keymap với các Command khác, nên đổi ở trang Keymap. Terminal Command built-in SHALL NOT bị xoá.

#### Scenario: File của Project đổi
- **WHEN** người dùng thêm `/deploy` vào `.logviewer/commands.toml` khi trang Terminal commands đang mở
- **THEN** `/deploy` xuất hiện trong nhóm của Project mà không cần mở lại Settings

#### Scenario: Lệnh của Project che lệnh của người dùng
- **WHEN** người dùng có `/restart` của riêng mình và Project cũng khai báo `/restart`
- **THEN** `/restart` của Project là lệnh chạy, và `/restart` của người dùng ghi "hidden by Project"

### Requirement: Trang Agents cho biết cách nối tới MCP Server
Khi MCP Server đang chạy, trang Agents SHALL hiện địa chỉ của server và một nút chép cấu hình kết nối gồm địa chỉ và header có token; token SHALL NOT hiện thành chữ trên trang. Khi MCP Server bật mà không chạy được, trang SHALL ghi lý do thay cho địa chỉ. Khi MCP Server tắt, Allow control và Port SHALL vẫn đổi được, và trang SHALL NOT hiện địa chỉ hay nút chép. Allow control SHALL có câu giải thích nói rõ nó cho agent chạy Command của Command Palette, trừ Terminal Command. Đổi Port khi server đang chạy SHALL chuyển server sang cổng mới ngay.

#### Scenario: Chép cấu hình
- **WHEN** MCP Server đang chạy ở cổng 47821 và người dùng bấm nút chép cấu hình
- **THEN** clipboard có địa chỉ `http://127.0.0.1:47821/mcp` và header `Authorization` với token, còn trang chỉ hiện địa chỉ

#### Scenario: Server không chạy được
- **WHEN** MCP Server bật nhưng cổng 47821 đang bị chương trình khác dùng
- **THEN** trang ghi không mở được cổng 47821 và không hiện nút chép

#### Scenario: Đổi cổng
- **WHEN** MCP Server đang chạy ở 47821 và người dùng đổi Port thành 50100
- **THEN** server nghe ở 50100, cổng 47821 đóng, và trang hiện địa chỉ mới

### Requirement: Trang Plugins
Trang Plugins SHALL liệt kê mọi Reader Plugin, mỗi mục có tên, version, loại ("Reader"), các Log Format đang dùng nó (hoặc "no Log Format yet"), kết quả đọc gần nhất (số dòng đã đọc và số lỗi). Trang SHALL có nút "Install Plugin…" mở hộp chọn một thư mục hoặc file `.zip` có `plugin.toml`. Trước khi cài, app SHALL hiện tên, version và câu "Reads only the log lines the app gives it: no files, network or commands", và người dùng SHALL xác nhận. Sau khi cài, app SHALL đề nghị gắn plugin vào các Log Format mà manifest gợi ý. Cài lại plugin cùng tên SHALL là cập nhật nó. Mỗi mục SHALL có menu với Reload (nạp lại file `.wasm` không cần cài lại, đọc lại telemetry của các Log Space đang mở dùng nó), Show in Finder / Show in Explorer theo hệ điều hành, và Remove. Remove SHALL Undo được. Plugin không nạp được (sai version hợp đồng, file `.wasm` hỏng, cần quyền ngoài sandbox) SHALL hiện trong danh sách với lý do.

#### Scenario: Cài plugin
- **WHEN** người dùng bấm "Install Plugin…", chọn thư mục `logcat-otel/` và xác nhận
- **THEN** danh sách có `logcat-otel 0.1.0 · Reader`, và app đề nghị gắn nó vào "Logcat (threadtime)" và "Logcat (time)"

#### Scenario: Gỡ rồi Undo
- **WHEN** người dùng Remove `syslog-otel` rồi Undo
- **THEN** `syslog-otel` lại có trong danh sách và các Log Format dùng nó vẫn chỉ định nó

#### Scenario: Plugin sai version
- **WHEN** thư mục plugins có một plugin dựng theo `logapp:telemetry@0.0.1`
- **THEN** mục của nó ghi "needs API 0.0.1 (app: 0.1.0)" và không Log Format nào đọc được bằng nó

