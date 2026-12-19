## MODIFIED Requirements

### Requirement: Phần Telemetry
Phần Telemetry SHALL mặc định gập, với dòng tiêu đề "Telemetry: none" khi Log Format chưa có bộ đọc telemetry, "Telemetry: OTLP (built-in)" khi bộ đọc là OTLP JSON Lines, và "Telemetry: <plugin> <version>" khi là một Reader Plugin. Mở ra, phần này SHALL có ô chọn "Read with" gồm None, OTLP JSON Lines, mọi Reader Plugin đã cài, và mục "Install Plugin…" mở việc cài plugin. Khi chọn một Reader Plugin, phần này SHALL hiện settings của plugin theo manifest của nó (ô chữ, ô số hay công tắc, có nhãn và giá trị mặc định). Log Format dựng sẵn "OTLP JSON Lines" SHALL ghi "Telemetry: OTLP (built-in)" và SHALL NOT sửa được phần này. Bộ đọc và settings SHALL được lưu cùng Log Format bằng nút Save như mọi phần khác. Log Format từng có Telemetry Mapping SHALL hiện một lần, ở phần này, rằng Telemetry Mapping không còn và cần chọn bộ đọc trong "Read with".

#### Scenario: Chọn plugin và settings
- **WHEN** người dùng chọn `logcat-otel` trong "Read with" của Log Format "Logcat (threadtime)"
- **THEN** phần Telemetry hiện ô "Log tag" với giá trị mặc định `OTel`, và tiêu đề ghi "Telemetry: logcat-otel 0.1.0"

#### Scenario: Mapping cũ
- **WHEN** người dùng mở trình soạn của Log Format từng có Telemetry Mapping
- **THEN** phần Telemetry ghi "Telemetry: none" kèm một dòng báo Telemetry Mapping không còn, và dòng báo đó không hiện lại sau khi Save

### Requirement: Preview của Telemetry
Khi Log Format có bộ đọc telemetry, Preview SHALL đọc các dòng đang preview bằng bộ đọc đó (với Reader Plugin là settings đang soạn, chưa cần Save) và SHALL ghi thêm số Span, số Log Record, số dòng không thành bản ghi và số lỗi. Mỗi dòng của Preview SHALL có nhãn loại bản ghi mà nó thuộc về; các Chunk của một Chunked Record SHALL có chung một nhãn. Rê chuột lên dòng có lỗi SHALL hiện field và lý do lỗi. Plugin lỗi hay quá thời gian trên Preview SHALL được ghi trên Preview, không làm treo trình soạn.

#### Scenario: Đếm trên Preview
- **WHEN** Preview có 20 dòng, trong đó 6 dòng là Chunk của 2 span, 11 dòng sinh Log Record, 2 dòng không thành bản ghi và 1 dòng là span thiếu span id
- **THEN** Preview ghi "2 spans · 11 logs · 2 skipped · 1 error", ba Chunk của mỗi span có chung một nhãn span, và dòng thiếu span id có nhãn lỗi
