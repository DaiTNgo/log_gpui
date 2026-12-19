## ADDED Requirements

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

## MODIFIED Requirements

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
