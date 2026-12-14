## ADDED Requirements

### Requirement: Device cho phép agent dùng
Settings của mỗi Device SHALL có ô "Agents may use this Device", tắt theo mặc định và được lưu cùng Device. Device import từ `~/.ssh/config` SHALL có ô này tắt. Qua MCP Server, kết nối một Device, Transfer trên nó, chạy Terminal Command trên nó, và mở Live Log Space nghe trên nó SHALL chỉ được làm khi cả công tắc Allow devices lẫn ô này của Device đó đang bật; nếu không, lời gọi SHALL bị từ chối với lỗi nói cái nào đang tắt. Ô này SHALL NOT đổi được qua MCP Server.

#### Scenario: Device chưa được đánh dấu
- **WHEN** Allow devices bật, Device "prod-2" có ô tắt, và agent yêu cầu kết nối "prod-2"
- **THEN** tool trả lỗi nói "prod-2" chưa được cho agent dùng, và không kết nối nào được mở

#### Scenario: Device được đánh dấu
- **WHEN** Allow devices bật, Device "test-gw" có ô bật, và agent yêu cầu kết nối "test-gw"
- **THEN** Device kết nối, và dòng "test-gw" ở dock Devices hiện trạng thái đã nối

#### Scenario: Agent không tự cho phép
- **WHEN** agent cố bật ô "Agents may use this Device" của "prod-2" qua bất kỳ tool nào
- **THEN** tool trả lỗi và ô vẫn tắt
