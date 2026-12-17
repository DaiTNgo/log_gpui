# telemetry-mapping Specification

## Purpose
Đọc dòng log thành bản ghi OpenTelemetry: Telemetry Mapping khai báo gắn với Log Format, bộ đọc OTLP dựng sẵn, và Assembler dựng trace từ các bản ghi.

## Requirements
### Requirement: Telemetry Mapping gắn với Log Format
Một Log Format SHALL có thể có không hoặc một Telemetry Mapping, lưu cùng Log Format trong `log_formats.json`. Telemetry Mapping SHALL đổi mỗi dòng mà Log Format đã tách thành cột ra không hoặc nhiều bản ghi của Telemetry Model (Span, phần bắt đầu của span, phần kết thúc của span, Log Record). Mapping SHALL chỉ dựa trên cột của chính dòng đó, Source File của dòng và các hằng số; mapping SHALL NOT đọc dòng khác. Log Format không có Telemetry Mapping SHALL NOT sinh bản ghi nào, trừ khi file là OTLP JSON Lines (xem "Bộ đọc OTLP JSON Lines dựng sẵn"). `log_formats.json` ghi bởi bản cũ (không có mapping) SHALL đọc được như trước.

#### Scenario: Log Format không có mapping
- **WHEN** Log Space mở một file Spring Boot mà Log Format "Spring Boot" không có Telemetry Mapping
- **THEN** Telemetry Model của Log Space không có Span và Log Record nào từ file đó

#### Scenario: Đọc file cấu hình cũ
- **WHEN** `log_formats.json` có một Log Format không có trường `telemetry`
- **THEN** Log Format đó đọc được, hoạt động như trước và không có Telemetry Mapping

### Requirement: Phân loại dòng
Telemetry Mapping SHALL có một danh sách quy tắc có thứ tự. Mỗi quy tắc gồm một điều kiện trên một cột (bằng, chứa, hoặc khớp glob; điều kiện có thể để trống, nghĩa là luôn đúng) và một loại bản ghi: Span, Span Start, Span End, Log hoặc Skip. Quy tắc đầu tiên có điều kiện đúng SHALL quyết định loại của dòng. Dòng không khớp quy tắc nào SHALL là Skip. Continuation Line SHALL thuộc về bản ghi của Parent Line của nó và SHALL NOT tự sinh bản ghi.

#### Scenario: Dòng span và dòng log trong cùng file
- **WHEN** mapping có quy tắc `event = span → Span` rồi quy tắc trống `→ Log`, và file có một dòng `event=span` cùng một dòng `event=info`
- **THEN** dòng thứ nhất sinh một Span, dòng thứ hai sinh một Log Record

#### Scenario: Stack trace đi theo dòng cha
- **WHEN** dòng Log có ba Continuation Line `    at …` theo sau
- **THEN** chỉ có một Log Record, với body gồm dòng cha và ba Continuation Line

### Requirement: Gán field từ nguồn qua bộ chuyển đổi
Với mỗi field đích của loại bản ghi, mapping SHALL chọn một nguồn và một bộ chuyển đổi. Nguồn là một trong: một cột; một đường dẫn JSON bên trong giá trị của một cột (`attrs.http.method`); một hằng số; hoặc tên Source File. Bộ chuyển đổi SHALL được chọn trong danh sách đóng sau, không có script:
- `id`: hex, UUID có gạch, hoặc base64 → trace id 16 byte hoặc span id 8 byte. Chuỗi toàn số 0 hoặc rỗng là "không có".
- `time`: ISO 8601, hoặc số epoch. Đơn vị giây, mili giây, micro giây hay nano giây được nhận ra theo độ lớn của số, hoặc ghi rõ trong mapping → nano giây.
- `duration`: số kèm đơn vị (`412ms`, `1.2s`, `350us`), hoặc số với đơn vị mặc định ghi trong mapping → nano giây.
- `enum`: bảng chữ → giá trị cho kind, status và severity. App có sẵn bảng mặc định (`SERVER`, `server` → SERVER; `ERROR`, `error`, `fail` → ERROR; …), mapping có thể thêm hoặc đè từng mục.
- `kv`: `a=1 b="x y"` → các attribute.
- `json`: một object JSON → các attribute, key lồng nhau nối bằng dấu chấm.
- `text`, `number`: giữ nguyên dưới dạng chuỗi, hoặc đọc thành số.

Field đích của Span gồm: trace id, span id, parent span id, name, kind, start, end, duration, status code, status message, service name, attributes. Field đích của Log Record gồm: time, severity, body, trace id, span id, service name, attributes. Khi không gán, body của Log Record SHALL là cột `message`, time SHALL là cột `timestamp`, severity SHALL là cột `level` qua bảng enum mặc định.

#### Scenario: Id dạng UUID
- **WHEN** cột `trace` có giá trị `5b8efff7-9803-8103-d269-b633813fc60c` và trace id được gán từ `trace` qua `id`
- **THEN** trace id của Span là `5b8efff798038103d269b633813fc60c`

#### Scenario: Thời gian epoch mili giây
- **WHEN** start được gán từ cột `ts` có giá trị `1765900000000` qua `time` không ghi đơn vị
- **THEN** start của Span là `1765900000000000000` nano giây

#### Scenario: Attribute dạng k=v
- **WHEN** attributes được gán từ cột `attrs` có giá trị `http.method=POST http.route="/orders"` qua `kv`
- **THEN** Span có attribute `http.method = POST` và `http.route = /orders`

### Requirement: Thời gian của span từ hai trong ba field
Span SHALL có start và end. Mapping SHALL gán được bất kỳ hai trong ba field start, end, duration; field thứ ba SHALL được tính từ hai field kia. Khi cả ba được gán mà không khớp nhau, start và end SHALL được dùng, và dòng SHALL được đếm vào chẩn đoán với lý do "duration không khớp start/end".

#### Scenario: Start và duration
- **WHEN** span có start `10:00:00.000` và duration `412ms`
- **THEN** end của span là `10:00:00.412`

### Requirement: Field bắt buộc và field thiếu
Span SHALL cần trace id, span id, name và thời gian (xem "Thời gian của span từ hai trong ba field"). Log Record SHALL cần time và body. Bản ghi thiếu field bắt buộc, hoặc có field bắt buộc mà bộ chuyển đổi không đọc được, SHALL bị bỏ và đếm vào chẩn đoán. Field không bắt buộc bị thiếu SHALL lấy giá trị mặc định: không có parent (root), kind INTERNAL, status UNSET, service name "unknown", không có attribute. Một field không bắt buộc mà bộ chuyển đổi không đọc được SHALL được coi như thiếu và đếm vào chẩn đoán; bản ghi SHALL NOT bị bỏ vì lý do đó.

#### Scenario: Span thiếu span id
- **WHEN** một dòng Span có cột span id rỗng
- **THEN** không có Span nào từ dòng đó, và chẩn đoán đếm thêm một lỗi "span id: thiếu" kèm số dòng đó

#### Scenario: Status lạ
- **WHEN** một dòng Span có status `WEIRD` không có trong bảng enum
- **THEN** Span vẫn được tạo với status UNSET, và chẩn đoán đếm một lỗi "status: giá trị không biết `WEIRD`"

### Requirement: Bộ đọc OTLP JSON Lines dựng sẵn
App SHALL đọc được file OTLP JSON Lines (mỗi dòng có một khoá gốc `resourceSpans`, `resourceLogs` hoặc `resourceMetrics`, theo đặc tả OTLP/JSON) mà không cần mapping người dùng viết. Một dòng SHALL sinh ra mọi Span và Log Record bên trong nó, giữ nguyên resource attributes, scope, events và links. Bộ đọc SHALL được dùng khi Log Format của file là Log Format dựng sẵn "OTLP JSON Lines", hoặc khi dòng không rỗng đầu tiên của file bắt đầu bằng `{"resourceSpans"`, `{"resourceLogs"` hay `{"resourceMetrics"`. Dòng `resourceMetrics` SHALL được bỏ qua trong change này và SHALL NOT bị đếm là lỗi. Bộ đọc SHALL chấp nhận id base64 (đổi sang hex), `parentSpanId` toàn số 0 (coi là rỗng) và số nguyên 64-bit ghi dạng number thay vì chuỗi; mỗi lần gặp những trường hợp này SHALL được ghi vào chẩn đoán ở dạng cảnh báo.

#### Scenario: File OTLP không cần chọn format
- **WHEN** người dùng mở `telemetry.jsonl` có dòng đầu `{"resourceSpans":[…]}` chứa ba span
- **THEN** Telemetry Model có ba Span đó, mỗi Span ghi Source File và số dòng là dòng 1

#### Scenario: Id base64
- **WHEN** một span OTLP có `traceId` là `W47/95gDgQPSabYzgT/GDA==`
- **THEN** trace id của Span là `5b8eff…` ở dạng hex, và chẩn đoán có một cảnh báo "trace id dạng base64"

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
Mỗi Log Space SHALL có một bảng chẩn đoán telemetry: số bản ghi bị bỏ và số cảnh báo, gom theo field và lý do. Mỗi nhóm SHALL ghi số lượng và Source File cùng số dòng của lần gặp đầu tiên. Bảng SHALL cập nhật khi có thêm dòng mới.

#### Scenario: Nhiều lỗi cùng lý do
- **WHEN** 120 dòng có trace id `n/a`
- **THEN** chẩn đoán có một nhóm "trace id: không phải hex/uuid/base64 · 120 dòng" với dòng đầu tiên gặp lỗi
