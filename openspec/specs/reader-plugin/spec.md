# reader-plugin Specification

## Purpose
TBD - created by archiving change reader-plugins. Update Purpose after archive.
## Requirements
### Requirement: Reader Plugin đọc dòng thành bản ghi
Reader Plugin SHALL là một WebAssembly component người dùng cài vào app, theo hợp đồng `logapp:telemetry` có version. App SHALL đưa cho plugin các dòng liền nhau của một file theo lô, dưới dạng một khối byte nguyên như trên đĩa kèm độ dài từng dòng và số dòng của dòng đầu. Khi đọc cả file, plugin SHALL trả về phần nhẹ của Span, Span Start, Span End và Log Record (id, tên, service, kind, status, thời gian, severity), mỗi bản ghi kèm khoảng dòng liền nhau đã tạo ra nó (dòng đầu và số dòng); dòng đầu là dòng của bản ghi. Attributes, events, resource và body SHALL NOT có trong lượt đọc cả file. Plugin SHALL trả thêm chẩn đoán (field, lý do, mức lỗi hay cảnh báo, dòng) và dòng đầu tiên nó còn giữ chờ dòng sau. Bản ghi có khoảng dòng nằm ngoài lô SHALL bị bỏ và ghi vào chẩn đoán. Bản ghi từ plugin SHALL đi vào Assembler như bản ghi từ mọi bộ đọc khác.

#### Scenario: Một dòng một span
- **WHEN** Log Format của `app.log` chọn plugin `json-trace` và dòng 12 là một span đủ field
- **THEN** Telemetry Model có span đó, với dòng của span là dòng 12 của `app.log`

#### Scenario: Chunked Record
- **WHEN** plugin `logcat-otel` đọc ba Chunk liền nhau ở dòng 40, 41, 42 của cùng một span
- **THEN** Telemetry Model có một span, dòng của span là 40, và chọn dòng 41 hay 42 trong Main View đều chọn span đó trong tab Traces

### Requirement: Hợp đồng có version
Mỗi plugin SHALL ghi trong manifest version hợp đồng nó dựng theo. App SHALL từ chối cài plugin dựng theo version app không có, và SHALL nói version của plugin và version app có.

#### Scenario: Plugin cũ
- **WHEN** người dùng cài plugin ghi `api = "logapp:telemetry@0.0.1"` trên app có `0.1.0`
- **THEN** app không cài plugin đó và báo "needs API 0.0.1 (app: 0.1.0)"

### Requirement: Sandbox và giới hạn
Plugin SHALL chỉ thấy các dòng app đưa cho nó. Plugin SHALL NOT đọc hay ghi file, dùng mạng hay chạy lệnh; plugin cần những thứ đó SHALL NOT nạp được. Mỗi lần đọc một lô SHALL có giới hạn bộ nhớ và thời gian. Plugin lỗi, quá bộ nhớ hay quá thời gian SHALL làm dừng đọc telemetry của file đó và SHALL được ghi vào chẩn đoán kèm tên plugin và lý do; Main View, các file khác và app SHALL chạy tiếp.

#### Scenario: Plugin treo
- **WHEN** plugin chạy vòng lặp vô hạn trên một lô của `a.log`, trong Log Space có cả `b.log`
- **THEN** đọc telemetry của `a.log` dừng với chẩn đoán "plugin: quá thời gian", span của `b.log` vẫn hiện, và Main View cuộn bình thường

### Requirement: Đọc dần và giữ dòng cho Live
Plugin SHALL giữ trạng thái giữa các lô của cùng một file suốt đời Telemetry Model. Với Live Log Space, dòng mới SHALL được đưa cho cùng phiên đọc đó. Với file không Live, lô cuối SHALL báo cho plugin là hết file; bản ghi còn dở lúc đó SHALL được plugin bỏ và ghi vào chẩn đoán.

#### Scenario: Chunk tới sau
- **WHEN** Live Log Space nhận Chunk 1/2 của span `7f3a…`, rồi một giây sau nhận Chunk 2/2
- **THEN** span `7f3a…` chưa có trước khi Chunk 2/2 tới, và có ngay sau đó

#### Scenario: File hết giữa chừng
- **WHEN** file tĩnh kết thúc sau Chunk 1/3 của một span
- **THEN** span đó không có, và chẩn đoán có "chunk: file ended before last chunk" ở dòng của Chunk 1/3

### Requirement: Đọc lại khi chọn span
Khi người dùng chọn một span hay một Log Record, app SHALL đọc lại khoảng dòng của bản ghi đó (với span có Span Start và Span End: cả hai khoảng) và đưa cho plugin đọc lại; lần đọc lại SHALL trả bản ghi đầy đủ, gồm attributes, events, resource và body. Cùng các dòng SHALL cho cùng bản ghi. Khi đọc lại không ra bản ghi có cùng trace id và span id, chi tiết span SHALL nói điều đó thay vì hiện dữ liệu sai.

#### Scenario: Chi tiết span từ Chunk
- **WHEN** người dùng chọn span ghép từ ba Chunk ở dòng 40–42
- **THEN** chi tiết span hiện attributes đọc từ text đã nối của cả ba Chunk

#### Scenario: Lượt đọc cả file không mang attributes
- **WHEN** Log Space có 1 triệu span được đọc xong và người dùng chưa chọn span nào
- **THEN** chưa có attribute nào của span nào được đọc ra khỏi plugin

### Requirement: Khoảng dòng ngoài lô
App SHALL kiểm khoảng dòng của mọi bản ghi plugin trả về. Bản ghi có khoảng dòng không nằm trong lô vừa đưa (hoặc trong các dòng plugin đã báo là còn giữ) SHALL bị bỏ và chẩn đoán SHALL ghi "plugin: lines out of batch" kèm dòng đầu của lô.

#### Scenario: Plugin trả dòng sai
- **WHEN** lô gồm dòng 4 096–8 191 và plugin trả một span có khoảng dòng bắt đầu ở dòng 9 000
- **THEN** span đó không có trong Telemetry Model và chẩn đoán có "plugin: lines out of batch"

### Requirement: Chọn plugin qua Log Format
Một Log Format SHALL có thể chỉ định một bộ đọc telemetry: OTLP JSON Lines dựng sẵn, hoặc một Reader Plugin cùng settings của nó. File SHALL đọc telemetry bằng bộ đọc của Log Format mà nó đọc với. Plugin SHALL NOT tự chọn file: manifest SHALL NOT có glob hay mẫu dòng đầu. Manifest SHALL có thể gợi ý Log Format nên dùng plugin, và app SHALL đề nghị gắn plugin vào các Log Format đó lúc cài. Log Format chỉ định plugin chưa cài SHALL không có telemetry, và nhóm OpenTelemetry SHALL nói plugin nào thiếu.

#### Scenario: Chọn một lần
- **WHEN** người dùng gắn `logcat-otel` vào Log Format "Logcat (threadtime)" rồi hôm sau mở một file logcat khác đọc với Log Format đó
- **THEN** file mới có telemetry mà người dùng không phải chọn plugin lại

#### Scenario: Plugin đã gỡ
- **WHEN** Log Format "Logcat (threadtime)" chỉ định `logcat-otel` mà plugin đã bị gỡ
- **THEN** file đọc với Log Format đó không có telemetry, và nhóm OpenTelemetry báo "Plugin logcat-otel is not installed" kèm nút mở Settings › Plugins

### Requirement: Settings của plugin
Manifest SHALL có thể khai báo settings (tên, kiểu chữ/số/bật-tắt, mặc định, nhãn). Mỗi Log Format dùng plugin SHALL giữ giá trị settings riêng của nó, và app SHALL đưa các giá trị đó cho plugin khi đọc.

#### Scenario: Hai Log Format, hai tag
- **WHEN** Log Format A dùng `logcat-otel` với tag `OTel` và Log Format B dùng nó với tag `Trace`
- **THEN** file đọc với A lấy span từ dòng tag `OTel`, file đọc với B lấy span từ dòng tag `Trace`

### Requirement: Chỉ người dùng cài hay gỡ plugin
Chỉ người dùng SHALL cài, cập nhật, gỡ plugin hay đổi bộ đọc của Log Format. MCP Server SHALL NOT có tool nào làm những việc đó; agent SHALL vẫn đọc được kết quả telemetry như trước.

#### Scenario: Agent không cài được
- **WHEN** một agent trong Agent Group tìm cách cài một plugin
- **THEN** không có tool nào cho việc đó, và danh sách plugin không đổi

### Requirement: Telemetry Mapping cũ bị bỏ qua
`log_formats.json` ghi bởi bản cũ SHALL đọc được. Telemetry Mapping trong đó SHALL bị bỏ qua và SHALL mất ở lần lưu sau. Log Format từng có mapping SHALL báo một lần trong trình soạn rằng Telemetry Mapping không còn, và chỉ tới "Read with". Log Format có `telemetry` kiểu OTLP SHALL đọc bằng OTLP JSON Lines như trước.

#### Scenario: Mở file cấu hình có mapping
- **WHEN** `log_formats.json` có Log Format "Orders" với một Telemetry Mapping
- **THEN** "Orders" đọc được và không có telemetry, trình soạn của nó báo mapping không còn một lần, và lần lưu sau `log_formats.json` không còn mapping đó

