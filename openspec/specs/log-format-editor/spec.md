# log-format-editor Specification

## Purpose
Trình soạn Log Format: màn để tạo và sửa một Log Format, mở thành một tab trong cửa sổ như Settings. Spec này quy định màn hình: cách mở, bố cục, bảng Fields, Preview, thư viện Format Token và cách lưu. Cú pháp template, danh sách Format Token, luật báo lỗi khi gõ và cách đọc dòng không khớp do spec `log-format` của change `custom-columns` quy định; spec này không nhắc lại.
## Requirements
### Requirement: Mở trình soạn thành một tab
Hệ thống SHALL mở trình soạn Log Format thành một tab ở vùng giữa của cửa sổ, tên là tên Log Format, kèm dòng phụ "Log Format". Tab mở từ nút Edit… của một mục, hoặc từ nút "+ New Log Format", ở trang Settings › Log Formats. Mở trình soạn SHALL NOT đóng tab Settings. Mỗi Log Format SHALL có tối đa một tab trình soạn; mở lại một Log Format đang có tab SHALL chuyển tới tab đó. Đóng tab trình soạn khi tab Settings còn mở SHALL chuyển về tab Settings.

#### Scenario: Mở từ Settings
- **WHEN** người dùng ở Settings › Log Formats và bấm Edit… của "Spring Boot"
- **THEN** tab "Spring Boot · Log Format" mở ở vùng giữa, và tab Settings vẫn còn trên thanh tab

#### Scenario: Đóng thì về Settings
- **WHEN** tab Settings còn mở và người dùng đóng tab "Spring Boot · Log Format"
- **THEN** tab Settings được chọn

#### Scenario: Log Format mới
- **WHEN** người dùng bấm "+ New Log Format"
- **THEN** một tab trình soạn mới mở với tên tạm "New Log Format", template khởi đầu `%{TIMESTAMP:timestamp} %{LEVEL:level} %{GREEDY:message}`, và chưa có Log Format nào được thêm vào thư viện cho tới khi người dùng lưu

### Requirement: Bố cục trình soạn
Trình soạn SHALL có:
- Ở trên cùng: đường dẫn Settings › Log Formats › tên, một dòng trạng thái, và hai nút Revert và Save.
- Ở thân, từ trên xuống: Name; danh sách glob tên file mà Log Format tự áp; nơi Log Format đang được dùng; ô Template; bảng Fields; phần Telemetry; Preview.
- Ở cột phải: các mẫu dựng sẵn và thư viện Format Token.

Ô Template SHALL tô mỗi `%{TOKEN:field}` theo màu của field đó, cùng màu với field trong bảng Fields và trong Preview. Dưới ô Template SHALL có một câu nhắc: một khoảng trắng khớp một hay nhiều khoảng trắng; `timestamp`, `level`, `module` và `message` điền vào cột cố định; các field khác thành Field Column mới.

#### Scenario: Màu khớp nhau
- **WHEN** template có `%{NUMBER:pid}`
- **THEN** `%{NUMBER:pid}` trong ô Template, dòng `pid` trong bảng Fields và phần pid của các dòng trong Preview có cùng một màu

### Requirement: Bảng Fields
Bảng Fields SHALL có một dòng cho mỗi field của template, theo thứ tự trong template. Mỗi dòng SHALL có tên field, Format Token của nó, cột mà field điền vào (cột cố định cho `timestamp`, `level`, `module`, `message`; tên Field Column mới cho field khác), và số dòng của Preview có giá trị cho field đó trên tổng số dòng. Bảng SHALL cập nhật theo template hợp lệ gần nhất.

#### Scenario: Field mới
- **WHEN** template có `[%{DATA:thread}]` và 4 trên 5 dòng chính của Preview khớp
- **THEN** bảng Fields có dòng `thread` · `DATA` · "new column" · "4 of 5 lines"

### Requirement: Preview trên dòng thật
Preview SHALL lấy tối đa 20 dòng thật từ một file mà Log Format đang được dùng hoặc có tên khớp glob của nó; đầu Preview SHALL ghi rõ file đó, và người dùng SHALL đổi được sang file khác đang mở. Nếu không có file nào như vậy, Preview SHALL lấy từ view đang mở gần nhất. Mỗi dòng khớp SHALL được tô theo field. Continuation Line SHALL được ghi là đi theo dòng trên và SHALL NOT bị tính là không khớp. Dòng không khớp SHALL được đánh dấu "not matched — stays in MESSAGE" (rule 39). Preview SHALL hiện số dòng khớp trên số dòng chính kèm phần trăm, và SHALL có nút nhảy tới dòng không khớp đầu tiên. Trong lúc template chưa hợp lệ, Preview, bảng Fields và số dòng khớp SHALL giữ kết quả của template hợp lệ gần nhất ở dạng mờ (rule 40).

#### Scenario: Đếm dòng khớp
- **WHEN** Preview có 6 dòng, trong đó 1 dòng `    at …` đi theo dòng trên và 1 dòng không khớp
- **THEN** Preview ghi "4 of 5 lines match (80%)"

#### Scenario: Template sai
- **WHEN** người dùng sửa `%{TIMESTAMP:timestamp}` thành `%{TIMESTMP:timestamp}` và ngừng gõ
- **THEN** `TIMESTMP` bị gạch chân đỏ với câu báo nó không phải Format Token, còn Preview giữ kết quả cũ ở dạng mờ kèm nhãn "Showing last valid pattern"

### Requirement: Thư viện Format Token và mẫu dựng sẵn
Cột phải SHALL liệt kê mọi Format Token, mỗi token có tên, một câu nói nó khớp gì và một ví dụ. Bấm một token SHALL thêm ` %{TOKEN:name}` vào cuối template và chọn sẵn phần `name` để người dùng gõ tên field. Cột phải SHALL có các mẫu dựng sẵn của spec `log-format`; chọn một mẫu SHALL thay template bằng template của mẫu, và Revert SHALL đưa template về như trước. Cột phải SHALL có mục "+ Custom token", mở ô nhập tên và regex; token tự tạo SHALL được lưu trong thư viện Log Format chung cho cả app và dùng được ở mọi Log Format.

#### Scenario: Thêm token
- **WHEN** người dùng bấm `IP` ở cột phải
- **THEN** template có thêm ` %{IP:name}` ở cuối, phần `name` được chọn, và Preview cập nhật

### Requirement: Lưu bằng nút, không áp ngay
Khác với Settings, sửa trong trình soạn SHALL NOT áp vào các file đang mở cho tới khi người dùng bấm Save, vì áp Log Format làm đọc lại file. Trước khi lưu, dòng trạng thái SHALL ghi rằng đây chỉ là Preview và các file đang mở vẫn dùng bản đã lưu. Nút Save SHALL ghi số file đang mở sẽ được đọc lại, ví dụ "Save · re-reads 3 files", và SHALL bị tắt khi template chưa hợp lệ hoặc không có gì thay đổi. Revert SHALL bỏ mọi sửa đổi chưa lưu. Đóng tab khi còn sửa đổi chưa lưu SHALL hỏi lại, với các lựa chọn Save, Discard và Cancel. Log Format built-in SHALL NOT bị ghi đè: Save trên Log Format built-in SHALL lưu thành một bản sao có tên mới.

#### Scenario: Lưu
- **WHEN** người dùng sửa template của "Spring Boot" đang được 3 file đang mở dùng, rồi bấm "Save · re-reads 3 files"
- **THEN** 3 file được đọc lại ở nền bằng template mới, và dòng trạng thái ghi đã áp cho 3 file

#### Scenario: Đóng khi chưa lưu
- **WHEN** template đã sửa nhưng chưa lưu và người dùng đóng tab
- **THEN** app hỏi Save, Discard hay Cancel trước khi đóng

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

