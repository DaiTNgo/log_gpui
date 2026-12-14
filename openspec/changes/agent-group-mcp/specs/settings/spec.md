## ADDED Requirements

### Requirement: Trang Agents có công tắc Allow devices
Trang Agents của Settings SHALL có ba công tắc theo thứ tự: MCP Server, Allow control, Allow devices. Allow devices SHALL tắt theo mặc định, SHALL chỉ bật được khi Allow control đang bật, và SHALL tự tắt khi Allow control tắt. Dưới công tắc SHALL có một dòng ghi nó cho phép gì (kết nối Device, Transfer, Terminal Command) và số Device đang được đánh dấu cho agent dùng. Bật hay tắt SHALL có hiệu lực với lời gọi MCP kế tiếp.

#### Scenario: Mặc định
- **WHEN** người dùng mở Settings › Agents lần đầu
- **THEN** cả ba công tắc đều tắt, và Allow devices không bấm được

#### Scenario: Tắt Allow control
- **WHEN** cả ba công tắc đang bật và người dùng tắt Allow control
- **THEN** Allow devices cũng tắt

#### Scenario: Chưa Device nào được đánh dấu
- **WHEN** người dùng bật Allow devices khi chưa Device nào có "Agents may use this Device"
- **THEN** dòng dưới công tắc ghi 0 Device, và nói ô đó nằm ở Settings của từng Device
