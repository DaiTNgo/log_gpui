## MODIFIED Requirements

### Requirement: Các trang của Settings
Settings SHALL có một cột trái liệt kê các trang theo thứ tự: Appearance, Log view, Live & remote, Memory, Keymap, Log Formats, Terminal commands. Appearance SHALL chứa Theme. Log view SHALL chứa Search Highlight, Syntax Color, Value Colors, Source Column và Density. Live & remote SHALL chứa Live Window, Load More Step, Full Read Limit, số file tối đa một Live Glob đọc cùng lúc và nhịp quét của Live Glob. Memory SHALL chứa Warm Tab Budget. Mỗi cài đặt SHALL hiện tên, nơi nó áp dụng khi cần, một câu giải thích, và một điều khiển: công tắc cho bật/tắt, ô số kèm đơn vị cho số, nhóm nút chọn một cho lựa chọn, danh sách chọn cho Theme. Density SHALL mặc định là Comfortable và SHALL là cùng một cài đặt với lệnh density trong Command Palette. Theme SHALL là cùng một cài đặt với lệnh "Theme: Select" trong Command Palette.

#### Scenario: Đơn vị đi kèm số
- **WHEN** người dùng mở trang Live & remote
- **THEN** Live Window hiện "100,000" kèm "lines", và Warm Tab Budget không có ở trang này mà ở trang Memory với đơn vị "MB"

#### Scenario: Density ở hai nơi
- **WHEN** người dùng chọn Compact bằng Command Palette rồi mở Settings › Log view
- **THEN** Density hiện Compact và có dấu đã đổi

#### Scenario: Theme ở hai nơi
- **WHEN** người dùng chọn "Gruvbox Dark" bằng "Theme: Select" rồi mở Settings › Appearance
- **THEN** Theme hiện "Gruvbox Dark" và có dấu đã đổi; bấm ↺ đưa app về "log_nsh Light"
