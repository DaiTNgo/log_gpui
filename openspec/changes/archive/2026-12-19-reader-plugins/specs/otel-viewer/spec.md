## MODIFIED Requirements

### Requirement: Nhóm OpenTelemetry trong Bottom View
Bottom View SHALL có nhóm OpenTelemetry, gồm đúng một tab tên "Traces". Nhóm SHALL có mặt khi Telemetry Model của Log Space đang hiện có ít nhất một Span, hoặc khi chẩn đoán telemetry của Log Space có ít nhất một lỗi. Log Format chỉ định một Reader Plugin chưa cài SHALL được tính là một lỗi chẩn đoán của file đọc với nó. Ngoài các trường hợp đó, nhóm SHALL NOT có trong hàng tab, nhưng chỗ đặt của nó SHALL được giữ cho lần sau. Nhóm SHALL có cả ba chỗ đặt như mọi phần khác (Tab, Left/Right, Window). Command Palette SHALL có lệnh "OpenTelemetry: Show Traces" để mở Bottom View ở tab này. Lệnh SHALL NOT có phím tắt mặc định. Khi Log Space không có telemetry, lệnh SHALL nói vì sao và SHALL có nút "Choose a Reader Plugin…" mở phần Telemetry của Log Format mà Log Space đọc với.

#### Scenario: Log Space có span
- **WHEN** người dùng mở một file OTLP JSON Lines có span
- **THEN** hàng tab của Bottom View có khung nhóm OpenTelemetry với tab "Traces"

#### Scenario: Log Space không có telemetry
- **WHEN** người dùng mở một file logcat mà Log Format của nó không chỉ định Reader Plugin nào
- **THEN** hàng tab không có nhóm OpenTelemetry

#### Scenario: Chọn plugin từ lệnh
- **WHEN** người dùng chạy "OpenTelemetry: Show Traces" trên Log Space đó
- **THEN** app nói Log Format của Log Space chưa có bộ đọc telemetry, và nút "Choose a Reader Plugin…" mở trình soạn của Log Format đó ở phần Telemetry

### Requirement: Chẩn đoán trong tab
Khi chẩn đoán telemetry của Log Space có lỗi hoặc cảnh báo, đầu tab Traces SHALL hiện tổng số đó. Bấm vào SHALL mở danh sách nhóm lỗi (bộ đọc, field, lý do, số lượng); nhóm từ Reader Plugin SHALL ghi tên và version plugin. Mỗi nhóm SHALL có nút mở dòng gặp lỗi đầu tiên trong Main View.

#### Scenario: Mở dòng lỗi
- **WHEN** chẩn đoán có nhóm "logcat-otel 0.1.0 · trace id: không phải hex/uuid/base64 · 120 dòng" và người dùng bấm nút mở dòng của nhóm đó
- **THEN** Main View tới dòng đầu tiên gặp lỗi đó

### Requirement: Trạng thái trống
Khi Log Space không có Span nào nhưng chẩn đoán có lỗi, tab SHALL nói rằng không dựng được span nào, hiện lỗi phổ biến nhất, và có nút "Telemetry Reader…" mở Log Format của file trong trình soạn ở phần Telemetry. Khi lỗi là Reader Plugin chưa cài, tab SHALL nói tên plugin đó và có nút mở Settings › Plugins thay cho nút kia. Khi ô lọc không khớp trace nào, danh sách SHALL nói điều đó và có nút xoá lọc.

#### Scenario: Plugin đọc sai hết
- **WHEN** mọi span plugin trả về đều bị bỏ vì "span id: thiếu"
- **THEN** tab Traces ghi rằng không có span nào, hiện lỗi "span id: thiếu", và có nút "Telemetry Reader…"

#### Scenario: Plugin chưa cài
- **WHEN** Log Format của Log Space chỉ định `logcat-otel` mà plugin không có
- **THEN** tab Traces ghi "Plugin logcat-otel is not installed" và có nút mở Settings › Plugins
