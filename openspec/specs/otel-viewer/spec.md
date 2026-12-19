# otel-viewer Specification

## Purpose
Nhóm OpenTelemetry của Bottom View và tab Traces của nó: danh sách trace, waterfall, chi tiết span, liên kết hai chiều với Main View, chẩn đoán và trạng thái trống.
## Requirements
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

### Requirement: Thanh kéo của tab Traces
Tab Traces SHALL có ba thanh kéo: giữa danh sách trace và waterfall, ở mép trái chi tiết span, và giữa cột tên span và phần thanh thời gian của waterfall. Khi kéo, chỉ một đường dẫn kèm số px đi theo con trỏ; độ rộng SHALL đổi một lần, khi buông chuột, và Esc SHALL bỏ lần kéo đó. Double click lên thanh kéo SHALL trả phần đó về độ rộng mặc định (danh sách 300, chi tiết 320, tên span 240). Độ rộng SHALL được nhớ cho cả app trong `otel_tab.tsv`. Không phần nào hẹp hơn mức tối thiểu của nó (danh sách 200, chi tiết 240, tên span 120, phần thanh 120), và waterfall SHALL luôn giữ ít nhất 240: khi không đủ chỗ, danh sách co về mức tối thiểu trước, rồi chi tiết span đè lên mép phải của waterfall thay vì đẩy nó đi.

#### Scenario: Kéo danh sách trace
- **WHEN** người dùng kéo thanh giữa danh sách trace và waterfall sang phải 100 px rồi buông
- **THEN** danh sách rộng 400 px và `otel_tab.tsv` ghi `list 400`

#### Scenario: Kéo không lấn waterfall
- **WHEN** người dùng kéo mép trái chi tiết span sang trái thật xa
- **THEN** chi tiết span dừng ở chỗ waterfall còn đúng 240 px

#### Scenario: Tab hẹp
- **WHEN** nhóm OpenTelemetry ở một cột rộng 440 px (hẹp nhất của nhóm) và một span đang được chọn
- **THEN** danh sách trace rộng 200 px, waterfall 240 px, và chi tiết span nằm đè lên mép phải của waterfall

### Requirement: Nội dung vừa với độ rộng
Danh sách trace hẹp hơn 300 px SHALL chỉ hiện cột Root span và Duration (span lỗi vẫn có chấm đỏ trước tên); từ 300 px trở lên SHALL hiện thêm Spans và Errors. Thang thời gian của waterfall SHALL có từ một đến bốn khoảng, mỗi nhãn có ít nhất 100 px, và không nhãn nào ra ngoài phần thanh. Tên span dài SHALL bị cắt trong cột tên, không đè lên thanh.

#### Scenario: Danh sách hẹp
- **WHEN** danh sách trace được kéo về 200 px
- **THEN** mỗi hàng hiện tên root span và duration, không hiện số span và số lỗi, và tên không bị duration đè lên

#### Scenario: Thang thời gian hẹp
- **WHEN** phần thanh của waterfall rộng 250 px
- **THEN** thang có ba nhãn: 0, giữa, và tổng thời gian ở cuối phần thanh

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

