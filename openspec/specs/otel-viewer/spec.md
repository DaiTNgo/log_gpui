# otel-viewer Specification

## Purpose
Nhóm OpenTelemetry của Bottom View và tab Traces của nó: danh sách trace, waterfall, chi tiết span, liên kết hai chiều với Main View, chẩn đoán và trạng thái trống.

## Requirements
### Requirement: Nhóm OpenTelemetry trong Bottom View
Bottom View SHALL có nhóm OpenTelemetry, gồm đúng một tab tên "Traces". Nhóm SHALL có mặt khi Telemetry Model của Log Space đang hiện có ít nhất một Span, hoặc khi chẩn đoán telemetry của Log Space có ít nhất một lỗi. Ngoài các trường hợp đó, nhóm SHALL NOT có trong hàng tab, nhưng chỗ đặt của nó SHALL được giữ cho lần sau. Nhóm SHALL có cả ba chỗ đặt như mọi phần khác (Tab, Left/Right, Window). Command Palette SHALL có lệnh "OpenTelemetry: Show Traces" để mở Bottom View ở tab này. Lệnh SHALL NOT có phím tắt mặc định.

#### Scenario: Log Space có span
- **WHEN** người dùng mở một file OTLP JSON Lines có span
- **THEN** hàng tab của Bottom View có khung nhóm OpenTelemetry với tab "Traces"

#### Scenario: Log Space không có telemetry
- **WHEN** người dùng mở một file logcat không có Telemetry Mapping
- **THEN** hàng tab không có nhóm OpenTelemetry

### Requirement: Dữ liệu dựng lười và hiện dần
Telemetry Model của một Log Space SHALL chỉ được dựng khi cần: lúc nhóm OpenTelemetry được mở lần đầu cho Log Space đó, hoặc lúc cần biết nhóm có mặt hay không. Việc dựng SHALL chạy ở nền, không chặn Main View. Trong lúc dựng, tab SHALL hiện những trace đã có, kèm tiến độ theo số dòng đã đọc. Với Live Log Space, dòng mới SHALL được thêm vào model khi tới; trace đang chọn SHALL được cập nhật mà không mất span đang chọn.

#### Scenario: File lớn
- **WHEN** người dùng mở tab Traces trên một file 100 MB
- **THEN** danh sách trace bắt đầu có dòng trước khi đọc hết file, và góc tab hiện tiến độ đọc

### Requirement: Bố cục tab Traces
Tab Traces SHALL có ba cột từ trái sang phải: danh sách trace, waterfall của trace đang chọn, và chi tiết span đang chọn. Khi bề rộng tab không đủ, cột chi tiết span SHALL đè lên phần phải của waterfall. Đầu tab SHALL có ô lọc danh sách trace và số trace đang hiện trên tổng số trace.

#### Scenario: Ba cột
- **WHEN** tab Traces đang mở, một trace và một span của nó đang được chọn
- **THEN** danh sách trace, waterfall và chi tiết span hiện cạnh nhau

### Requirement: Danh sách trace
Mỗi dòng của danh sách trace SHALL có: tên root span (hoặc "(thiếu span gốc)"), service của root, thời điểm bắt đầu, duration, số span và số span lỗi. Trace có span lỗi SHALL có dấu lỗi. Danh sách SHALL sắp mặc định theo thời điểm bắt đầu và SHALL sắp được theo duration hoặc số lỗi khi bấm tiêu đề cột. Ô lọc SHALL lọc theo trace id, tên span, service, hoặc theo điều kiện "chỉ trace có lỗi". Phím `j`/`k` SHALL chuyển dòng chọn khi danh sách đang có focus, và `Enter` SHALL mở trace đó trong waterfall.

#### Scenario: Sắp theo duration
- **WHEN** người dùng bấm tiêu đề cột duration
- **THEN** trace chậm nhất lên đầu danh sách

#### Scenario: Lọc theo trace id
- **WHEN** người dùng gõ `5b8e` vào ô lọc
- **THEN** danh sách chỉ còn những trace có trace id bắt đầu bằng `5b8e`

### Requirement: Waterfall
Waterfall SHALL vẽ cây span của trace đang chọn: mỗi span một hàng, thụt lề theo độ sâu, với thanh có vị trí và độ dài theo start và end trên trục thời gian của trace. Màu thanh SHALL theo service. Span lỗi SHALL có thanh màu lỗi. Hàng có con SHALL gập/mở được (`←`/`→` khi waterfall có focus). Log Record gắn vào span SHALL hiện là chấm nhỏ trên thanh, đúng thời điểm của log. Span đang mở (chưa có end) SHALL có thanh nét đứt. Root ảo và nhóm "Span không tìm thấy cha" SHALL có viền nét đứt kèm một câu giải thích khi rê chuột. Span bị lệch đồng hồ SHALL có biểu tượng cảnh báo. Trace có trên 10.000 span SHALL mặc định gập từ độ sâu 3 và SHALL chỉ vẽ những hàng đang thấy.

#### Scenario: Span lỗi
- **WHEN** span `payment` có status ERROR
- **THEN** thanh của `payment` có màu lỗi

#### Scenario: Log trên thanh
- **WHEN** span `POST /orders` có một Log Record lúc 380 ms sau khi span bắt đầu
- **THEN** thanh của span có một chấm ở vị trí 380 ms; rê chuột lên chấm hiện body của log

### Requirement: Chi tiết span
Cột chi tiết span SHALL hiện: tên, kind, status và status message, start, duration, phần trăm duration so với trace, service, trace id và span id (bấm để sao chép), attributes chia thành nhóm span và resource, events, và Log Record gắn vào span. Mỗi Log Record SHALL có nút mở dòng của nó trong Main View. Chi tiết span SHALL có nút "Mở dòng gốc".

#### Scenario: Xem attribute
- **WHEN** người dùng chọn một span có attribute `http.route = /orders`
- **THEN** cột chi tiết span có `http.route` · `/orders` trong nhóm attribute của span

### Requirement: Liên kết hai chiều với Main View
Chọn một span trong waterfall, hoặc bấm "Mở dòng gốc", SHALL đưa Main View tới dòng gốc của span: Source File và số dòng mà span được đọc ra, hoặc với span ghép từ hai dòng thì là dòng Span Start. Dòng đó SHALL trở thành dòng hiện tại. Khi dòng hiện tại của Main View là dòng gốc của một Span, hoặc là một Log Record có trace id, mà tab Traces đang hiện, tab SHALL chọn trace đó, và chọn span đó nếu có span id. Việc đổi chọn qua lại giữa Main View và tab SHALL NOT tạo vòng lặp.

#### Scenario: Từ span tới dòng
- **WHEN** người dùng chọn span `payment` có dòng gốc là `spans.log` dòng 4821
- **THEN** Main View cuộn tới dòng 4821 của `spans.log` và dòng đó là dòng hiện tại

#### Scenario: Từ dòng log tới span
- **WHEN** tab Traces đang hiện và người dùng bấm một dòng log có trace id `5b8e…`, span id `eee1…`
- **THEN** tab chọn trace `5b8e…`, waterfall chọn và cuộn tới span `eee1…`

### Requirement: Chẩn đoán trong tab
Khi chẩn đoán telemetry của Log Space có lỗi hoặc cảnh báo, đầu tab Traces SHALL hiện tổng số đó. Bấm vào SHALL mở danh sách nhóm lỗi (field, lý do, số lượng). Mỗi nhóm SHALL có nút mở dòng gặp lỗi đầu tiên trong Main View.

#### Scenario: Mở dòng lỗi
- **WHEN** chẩn đoán có nhóm "trace id: không phải hex/uuid/base64 · 120 dòng" và người dùng bấm nút mở dòng của nhóm đó
- **THEN** Main View tới dòng đầu tiên gặp lỗi đó

### Requirement: Trạng thái trống
Khi Log Space không có Span nào nhưng chẩn đoán có lỗi, tab SHALL nói rằng không dựng được span nào, hiện lỗi phổ biến nhất, và có nút mở Log Format của file trong trình soạn ở phần Telemetry. Khi ô lọc không khớp trace nào, danh sách SHALL nói điều đó và có nút xoá lọc.

#### Scenario: Mapping sai hết
- **WHEN** mọi dòng span đều bị bỏ vì "span id: thiếu"
- **THEN** tab Traces ghi rằng không có span nào, hiện lỗi "span id: thiếu", và có nút "Edit Telemetry Mapping"
