## MODIFIED Requirements

### Requirement: Field bắt buộc và field thiếu
Span SHALL cần trace id, span id, name, và start hoặc end. Log Record SHALL cần time và body. Bản ghi từ bất kỳ bộ đọc nào (OTLP JSON Lines hay Reader Plugin) thiếu field bắt buộc SHALL bị bỏ và đếm vào chẩn đoán. Field không bắt buộc bị thiếu SHALL lấy giá trị mặc định: không có parent (root), kind INTERNAL, status UNSET, service name "unknown", không có attribute.

#### Scenario: Span thiếu span id
- **WHEN** một Reader Plugin trả về một Span có span id rỗng từ dòng 7
- **THEN** không có Span nào từ dòng đó, và chẩn đoán đếm thêm một lỗi "span id: thiếu" kèm dòng 7

#### Scenario: Span không ghi kind
- **WHEN** một Reader Plugin trả về một Span không ghi kind và không ghi service
- **THEN** Span có kind INTERNAL và service name "unknown"

### Requirement: Chẩn đoán mapping
Mỗi Log Space SHALL có một bảng chẩn đoán telemetry: số bản ghi bị bỏ và số cảnh báo, gom theo bộ đọc, field và lý do. Chẩn đoán SHALL gồm cả những gì bộ đọc tự báo (Reader Plugin trả về field, lý do và dòng) và những gì Assembler thấy. Mỗi nhóm SHALL ghi số lượng, tên và version của plugin khi bộ đọc là Reader Plugin, và Source File cùng số dòng của lần gặp đầu tiên. Bảng SHALL cập nhật khi có thêm dòng mới.

#### Scenario: Nhiều lỗi cùng lý do
- **WHEN** plugin `logcat-otel 0.1.0` báo 120 lần "trace id: không phải hex/uuid/base64"
- **THEN** chẩn đoán có một nhóm "logcat-otel 0.1.0 · trace id: không phải hex/uuid/base64 · 120 dòng" với dòng đầu tiên gặp lỗi

## REMOVED Requirements

### Requirement: Telemetry Mapping gắn với Log Format
**Reason**: Telemetry Mapping bị bỏ (ADR-0037): nó chỉ đọc được những dạng log đoán trước, không đọc được Chunk, id thập phân hay event.
**Migration**: Chọn một Reader Plugin cho Log Format trong phần Telemetry ("Read with"); mapping cũ trong `log_formats.json` bị bỏ qua (xem `reader-plugin`, "Telemetry Mapping cũ bị bỏ qua").

### Requirement: Phân loại dòng
**Reason**: Việc dòng nào là span, log hay bỏ qua, và cách Continuation Line thuộc về bản ghi nào, giờ do Reader Plugin quyết định.
**Migration**: Viết hoặc chọn Reader Plugin phân loại dòng theo log của mình; plugin mẫu `json-trace` và `logcat-otel` trong repo làm sẵn những dạng phổ biến để sửa theo.

### Requirement: Gán field từ nguồn qua bộ chuyển đổi
**Reason**: Danh sách bộ chuyển đổi đóng không đủ cho log thật; Reader Plugin đọc field bằng code của nó.
**Migration**: Đọc field trong Reader Plugin; settings của plugin thay cho những lựa chọn đơn giản (tên key, tên tag).

### Requirement: Thời gian của span từ hai trong ba field
**Reason**: Tính end từ start và duration là việc của bộ đọc, không còn là luật chung của app.
**Migration**: Reader Plugin trả về start và end; template plugin có sẵn hàm đọc duration có đơn vị.
