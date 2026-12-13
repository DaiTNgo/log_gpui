# status-bar-toggles Specification

## Purpose
TBD - created by archiving change bottom-view-group-boxes. Update Purpose after archive.
## Requirements
### Requirement: Nút bật chỉ đổi màu icon
Nút bật tắt ở status bar (các dock bên trái, Bottom View, hiện right dock) và nút chọn panel ở footer của right dock và của dock Device SHALL cho biết đang bật chỉ bằng màu accent của icon; khi tắt, icon SHALL ở màu muted. Các nút đó SHALL NOT có nền khi đang bật; nền SHALL chỉ hiện khi chuột ở trên nút.

#### Scenario: Bottom View đang hiện
- **WHEN** Bottom View đang hiện
- **THEN** icon Bottom View ở status bar có màu accent và nút không có nền

#### Scenario: Panel Columns của right dock
- **WHEN** right dock đang mở panel Columns
- **THEN** icon Columns ở footer có màu accent, không có nền, và icon Filter, Highlights ở màu muted

