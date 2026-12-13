## MODIFIED Requirements

### Requirement: Các trang của Settings
Settings SHALL có một cột trái liệt kê các trang theo thứ tự: Appearance, Log view, Live & remote, Memory, Agents, Keymap, Log Formats, Terminal commands. Appearance SHALL chứa Theme. Log view SHALL chứa Search Highlight, Syntax Color, Value Colors, Source Column và Density. Live & remote SHALL chứa Live Window, Load More Step, Full Read Limit, số file tối đa một Live Glob đọc cùng lúc và nhịp quét của Live Glob. Memory SHALL chứa Warm Tab Budget. Agents SHALL chứa MCP Server, Allow control và Port. Mỗi cài đặt SHALL hiện tên, nơi nó áp dụng khi cần, một câu giải thích, và một điều khiển: công tắc cho bật/tắt, ô số kèm đơn vị cho số, nhóm nút chọn một cho lựa chọn, danh sách chọn cho Theme. Density SHALL mặc định là Comfortable và SHALL là cùng một cài đặt với lệnh density trong Command Palette. Theme SHALL là cùng một cài đặt với lệnh "Theme: Select" trong Command Palette.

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

## ADDED Requirements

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
