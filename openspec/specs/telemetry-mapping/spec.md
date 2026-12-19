# telemetry-mapping Specification

## Purpose
Đọc dòng log thành bản ghi OpenTelemetry: Telemetry Mapping khai báo gắn với Log Format, bộ đọc OTLP dựng sẵn, và Assembler dựng trace từ các bản ghi.
## Requirements
### Requirement: Field bắt buộc và field thiếu
Span SHALL cần trace id, span id, name, và start hoặc end. Log Record SHALL cần time và body. Bản ghi từ bất kỳ bộ đọc nào (OTLP JSON Lines hay Reader Plugin) thiếu field bắt buộc SHALL bị bỏ và đếm vào chẩn đoán. Field không bắt buộc bị thiếu SHALL lấy giá trị mặc định: không có parent (root), kind INTERNAL, status UNSET, service name "unknown", không có attribute.

#### Scenario: Span thiếu span id
- **WHEN** một Reader Plugin trả về một Span có span id rỗng từ dòng 7
- **THEN** không có Span nào từ dòng đó, và chẩn đoán đếm thêm một lỗi "span id: thiếu" kèm dòng 7

#### Scenario: Span không ghi kind
- **WHEN** một Reader Plugin trả về một Span không ghi kind và không ghi service
- **THEN** Span có kind INTERNAL và service name "unknown"

### Requirement: Bộ đọc OTLP JSON Lines dựng sẵn
App SHALL đọc được file OTLP JSON Lines (mỗi dòng có một khoá gốc `resourceSpans`, `resourceLogs` hoặc `resourceMetrics`, theo đặc tả OTLP/JSON) mà không cần mapping người dùng viết. Một dòng SHALL sinh ra mọi Span và Log Record bên trong nó, giữ nguyên resource attributes, scope, events và links. Bộ đọc SHALL được dùng khi Log Format của file chỉ định OTLP JSON Lines (kể cả Log Format dựng sẵn "OTLP JSON Lines"), hoặc khi Log Format của file không chỉ định bộ đọc nào và dòng không rỗng đầu tiên của file bắt đầu bằng `{"resourceSpans"`, `{"resourceLogs"` hay `{"resourceMetrics"`. Khi Log Format của file chỉ định một Reader Plugin, plugin đó SHALL đọc file, dù dòng đầu là OTLP. Dòng `resourceMetrics` SHALL được bỏ qua trong change này và SHALL NOT bị đếm là lỗi. Bộ đọc SHALL chấp nhận id base64 (đổi sang hex), `parentSpanId` toàn số 0 (coi là rỗng) và số nguyên 64-bit ghi dạng number thay vì chuỗi; mỗi lần gặp những trường hợp này SHALL được ghi vào chẩn đoán ở dạng cảnh báo.

#### Scenario: File OTLP không cần chọn format
- **WHEN** người dùng mở `telemetry.jsonl` có dòng đầu `{"resourceSpans":[…]}` chứa ba span
- **THEN** Telemetry Model có ba Span đó, mỗi Span ghi Source File và số dòng là dòng 1

#### Scenario: Id base64
- **WHEN** một span OTLP có `traceId` là `W47/95gDgQPSabYzgT/GDA==`
- **THEN** trace id của Span là `5b8eff…` ở dạng hex, và chẩn đoán có một cảnh báo "trace id dạng base64"

#### Scenario: Plugin của Log Format thắng dòng đầu OTLP
- **WHEN** file `mixed.jsonl` có dòng đầu `{"resourceSpans":[…]}` và Log Format của nó chỉ định Reader Plugin `json-trace`
- **THEN** `json-trace` đọc file đó, không phải bộ đọc OTLP

### Requirement: Ghép phần bắt đầu và kết thúc của span
Span Start và Span End có cùng trace id và span id SHALL được ghép thành một Span, bất kể dòng nào đứng trước. Các field gán ở cả hai phần SHALL lấy giá trị của Span End; attributes của hai phần SHALL được gộp. Span Start chưa có Span End SHALL hiện là span đang mở, với end tạm bằng thời điểm của dòng mới nhất trong Log Space. Span End không có Span Start SHALL hiện là span có end mà không có start, và SHALL được đếm vào chẩn đoán.

#### Scenario: End đứng trước start
- **WHEN** dòng 10 là Span End của span `eee1…` và dòng 40 là Span Start của span đó
- **THEN** có đúng một Span `eee1…`, start lấy từ dòng 40 và end lấy từ dòng 10

#### Scenario: Span chưa kết thúc trên Live Log Space
- **WHEN** Live Log Space nhận Span Start của span `a1…` mà chưa có Span End
- **THEN** span `a1…` hiện là đang mở; khi dòng Span End tới, span được cập nhật với end thật

### Requirement: Dựng trace và cây span
Mọi Span có cùng trace id SHALL thuộc một Trace. Trong Trace, cây span SHALL dựng theo parent span id. Span không có parent là root. Trace không có root SHALL có một root ảo tên "(thiếu span gốc)" bao từ start sớm nhất tới end muộn nhất của trace. Span có parent không có trong trace SHALL được gom dưới nhóm "Span không tìm thấy cha" ở cuối cây. Span con có start sớm hơn start của span cha SHALL được đánh dấu lệch đồng hồ. Thứ tự dòng trong file SHALL NOT ảnh hưởng tới kết quả.

#### Scenario: Thiếu root
- **WHEN** trace `5b8e…` có hai span, cả hai có parent `ffff…` không có trong file
- **THEN** trace có root ảo "(thiếu span gốc)", và hai span nằm trong nhóm "Span không tìm thấy cha"

#### Scenario: Lệch đồng hồ
- **WHEN** span cha bắt đầu lúc `10:00:00.100` và span con bắt đầu lúc `10:00:00.050`
- **THEN** span con có dấu lệch đồng hồ

### Requirement: Gắn Log Record vào span
Log Record có trace id và span id trùng với một Span SHALL được gắn vào Span đó. Log Record chỉ có trace id SHALL được gắn vào Trace đó. Việc gắn SHALL áp dụng cho Log Record từ mọi Source File trong cùng Log Space, kể cả file có Log Format khác với file sinh ra Span.

#### Scenario: Log từ file khác
- **WHEN** Log Space gồm `spans.log` (Span `eee1…`) và `app.log` (Log Record có span id `eee1…`)
- **THEN** Span `eee1…` có Log Record đó trong danh sách log của nó

### Requirement: Chẩn đoán mapping
Mỗi Log Space SHALL có một bảng chẩn đoán telemetry: số bản ghi bị bỏ và số cảnh báo, gom theo bộ đọc, field và lý do. Chẩn đoán SHALL gồm cả những gì bộ đọc tự báo (Reader Plugin trả về field, lý do và dòng) và những gì Assembler thấy. Mỗi nhóm SHALL ghi số lượng, tên và version của plugin khi bộ đọc là Reader Plugin, và Source File cùng số dòng của lần gặp đầu tiên. Bảng SHALL cập nhật khi có thêm dòng mới.

#### Scenario: Nhiều lỗi cùng lý do
- **WHEN** plugin `logcat-otel 0.1.0` báo 120 lần "trace id: không phải hex/uuid/base64"
- **THEN** chẩn đoán có một nhóm "logcat-otel 0.1.0 · trace id: không phải hex/uuid/base64 · 120 dòng" với dòng đầu tiên gặp lỗi

