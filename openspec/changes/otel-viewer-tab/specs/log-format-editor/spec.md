## MODIFIED Requirements

### Requirement: Bố cục trình soạn
Trình soạn SHALL có:
- Ở trên cùng: đường dẫn Settings › Log Formats › tên, một dòng trạng thái, và hai nút Revert và Save.
- Ở thân, từ trên xuống: Name; danh sách glob tên file mà Log Format tự áp; nơi Log Format đang được dùng; ô Template; bảng Fields; phần Telemetry; Preview.
- Ở cột phải: các mẫu dựng sẵn và thư viện Format Token.

Ô Template SHALL tô mỗi `%{TOKEN:field}` theo màu của field đó, cùng màu với field trong bảng Fields và trong Preview. Dưới ô Template SHALL có một câu nhắc: một khoảng trắng khớp một hay nhiều khoảng trắng; `timestamp`, `level`, `module` và `message` điền vào cột cố định; các field khác thành Field Column mới.

#### Scenario: Màu khớp nhau
- **WHEN** template có `%{NUMBER:pid}`
- **THEN** `%{NUMBER:pid}` trong ô Template, dòng `pid` trong bảng Fields và phần pid của các dòng trong Preview có cùng một màu

## ADDED Requirements

### Requirement: Phần Telemetry
Phần Telemetry SHALL mặc định gập, với dòng tiêu đề "Telemetry: none" khi Log Format chưa có Telemetry Mapping. Mở ra, phần này SHALL có: danh sách quy tắc phân loại dòng (điều kiện trên cột → loại bản ghi), thêm, xoá và kéo đổi thứ tự được; và cho mỗi loại bản ghi đang dùng, một bảng field đích với nguồn (chọn cột của bảng Fields, đường dẫn JSON, hằng số hoặc tên Source File) và bộ chuyển đổi. Field bắt buộc chưa gán SHALL được đánh dấu. Log Format dựng sẵn "OTLP JSON Lines" SHALL ghi "Telemetry: OTLP (built-in)" và SHALL NOT sửa được phần này. Telemetry Mapping SHALL được lưu cùng Log Format bằng nút Save như mọi phần khác.

#### Scenario: Field bắt buộc chưa gán
- **WHEN** có quy tắc `→ Span` mà field span id chưa có nguồn
- **THEN** dòng span id trong bảng field của Span được đánh dấu là bắt buộc và chưa gán

### Requirement: Preview của Telemetry
Khi Log Format có Telemetry Mapping, Preview SHALL ghi thêm, cho các dòng đang preview, số Span, số Log Record, số dòng Skip và số lỗi. Mỗi dòng của Preview SHALL có nhãn loại bản ghi mà nó sinh ra. Rê chuột lên dòng có lỗi SHALL hiện field và lý do lỗi.

#### Scenario: Đếm trên Preview
- **WHEN** Preview có 20 dòng, trong đó 8 dòng sinh Span, 11 dòng sinh Log Record và 1 dòng Span thiếu span id
- **THEN** Preview ghi "8 spans · 11 logs · 0 skipped · 1 error", và dòng thiếu span id có nhãn lỗi
