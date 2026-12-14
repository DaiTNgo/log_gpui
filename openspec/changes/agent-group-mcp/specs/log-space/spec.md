## MODIFIED Requirements

### Requirement: Tab theo view
Hệ thống SHALL mở mỗi Log Space và mỗi File View trong một tab riêng của người dùng. Mở một Log Space hoặc File View đã có tab của người dùng SHALL kích hoạt tab đó thay vì mở tab mới. Mỗi Agent Group SHALL có tối đa một Agent Tab cho mỗi Log Space và mỗi File View; Agent Tab SHALL NOT được tính là tab của người dùng, nên người dùng mở một Log Space chỉ có Agent Tab SHALL mở một tab mới của người dùng. Đóng tab bằng ✕, ⌘W hoặc "Close Tab" SHALL chỉ đóng tab, và Log Space SHALL vẫn còn.

#### Scenario: Mở lại
- **WHEN** tab "Payment" đang mở và người dùng bấm "Payment" trên sidebar
- **THEN** tab "Payment" được kích hoạt và số tab không đổi

#### Scenario: Log Space và File View là hai tab
- **WHEN** tab "Payment" đang mở và người dùng bấm `api.log` của "Payment"
- **THEN** một tab mới cho File View `api.log` được mở

#### Scenario: Đóng File View
- **WHEN** tab "Payment" và File View `api.log` đang mở, và người dùng đóng File View `api.log`
- **THEN** tab "Payment" vẫn mở và `api.log` vẫn thuộc "Payment"

#### Scenario: Log Space chỉ có Agent Tab
- **WHEN** nhóm "Claude Code" có Agent Tab trên "Payment", người dùng chưa có tab nào trên nó, và người dùng bấm "Payment" trên sidebar
- **THEN** một tab "Payment" của người dùng được mở, và Agent Tab vẫn còn trong nhóm

#### Scenario: Agent mở lại Log Space trong nhóm
- **WHEN** nhóm "Claude Code" đã có Agent Tab trên "Payment" và agent gọi `open_tab` với "Payment"
- **THEN** tool trả mã của Agent Tab đã có, và số tab của nhóm không đổi

## ADDED Requirements

### Requirement: Log Space do agent tạo
Log Space được tạo qua MCP Server SHALL là một Log Space thường: nằm ở sidebar, được lưu qua lần khởi động, và ở lại khi Agent Group đóng. Dòng của nó ở sidebar SHALL có dấu cho biết agent tạo, với tooltip ghi tên agent. Dấu SHALL được giữ qua lần khởi động.

#### Scenario: Agent mở file mới
- **WHEN** agent "Claude Code" gọi `open_tab` với đường dẫn `/tmp/trace/gw.log` chưa thuộc Log Space nào
- **THEN** sidebar có Log Space "gw.log" kèm dấu agent tạo, tooltip ghi "Claude Code"

#### Scenario: Đóng nhóm
- **WHEN** người dùng đóng nhóm "Claude Code" sau khi agent đã tạo Log Space "gw.log"
- **THEN** "gw.log" vẫn ở sidebar và người dùng mở được nó
