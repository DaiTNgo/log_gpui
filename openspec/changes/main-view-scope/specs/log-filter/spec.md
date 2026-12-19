## MODIFIED Requirements

### Requirement: Thẻ Message
Hệ thống SHALL có mục Message ở cuối danh sách chọn cột để thêm Filter. Thẻ Message SHALL NOT liệt kê checkbox giá trị; nó SHALL chỉ nhận Custom Value gõ tay, khớp các dòng có message chứa chuỗi đã nhập theo cùng quy tắc của Add value. Mỗi text SHALL có Value State Show hoặc Hide như các giá trị của cột khác (ADR-0024). Điều kiện trên MESSAGE SHALL xét message của Parent Line, nên Continuation Line đi theo Parent Line của nó. Thẻ Message của Filter chỉ thu hẹp Bottom View; thẻ Message của Scope là một thẻ khác.

#### Scenario: Thêm điều kiện trên message
- **WHEN** người dùng chọn Message trong danh sách chọn cột của Filter và thêm `timeout` ở Show
- **THEN** Focus Tab chỉ liệt kê các dòng có message chứa `timeout`, không phân biệt hoa thường, còn Main View không đổi

#### Scenario: Ẩn một text khỏi Focus
- **WHEN** người dùng thêm `retry` ở Hide trong thẻ Message của Filter
- **THEN** Focus Tab không liệt kê dòng nào có message chứa `retry`

#### Scenario: Thẻ Message không có checkbox
- **WHEN** người dùng mở thẻ Message
- **THEN** thẻ chỉ có ô nhập text, không có danh sách giá trị

### Requirement: Không còn các điểm vào cũ
Hệ thống SHALL NOT có panel "View", danh sách module cố định, "Saved View" hay panel Marker. Điều kiện của Filter SHALL chỉ nằm và chỉ hiện ở mục Filter của context sidebar. Lối tắt duy nhất ghi vào Filter từ một dòng SHALL là "Focus on …" của Line Menu và Selection Menu (xem `selection-menu`). Ghim cột trên Column Header, đổi độ rộng cột và Auto-fit SHALL vẫn hoạt động. Cạnh thanh Search SHALL NOT có Quick Settings hay Time Histogram. Density SHALL nằm ở Settings › Log view và Command Palette; hiện/ẩn Source Column SHALL nằm ở panel Columns. Hiện/ẩn và thứ tự cột và việc chọn Log Format SHALL nằm ở mục Columns của context sidebar.

#### Scenario: Các mục của context sidebar
- **WHEN** người dùng mở context sidebar
- **THEN** các mục là Scope, Filter, Highlights và Columns, không có View hay Marker

#### Scenario: Ghim cột vẫn dùng được
- **WHEN** người dùng bấm Pin Toggle trên Column Header `LEVEL`
- **THEN** cột `LEVEL` được ghim như trước

#### Scenario: Density ở Settings
- **WHEN** người dùng mở Settings › Log view
- **THEN** có lựa chọn Density, và thanh Search không có nút Quick Settings

### Requirement: Filter và Marker theo view
Hệ thống SHALL giữ một Filter chung cho mỗi Log Space và một Filter riêng cho mỗi File View, gồm cả Time Range, tự động lưu và khôi phục khi mở lại tab hoặc khởi động lại ứng dụng (đảo quyết định "Filter không được giữ qua khởi động lại" của ADR-0030; xem ADR-0040). Việc tạm dừng Filter SHALL NOT được giữ. Filter SHALL tách khỏi Scope: mỗi thứ được lưu riêng. Marker SHALL gắn với một dòng của một file, và SHALL hiện ở mọi view có dòng đó. Hệ thống SHALL NOT lưu Search Expression, vì Search History dùng chung toàn app đã giữ các lần Search trước. Hệ thống SHALL NOT có preset Filter theo Project.

#### Scenario: Filter chung của Log Space
- **WHEN** người dùng đặt Filter `level` = `ERROR` trong Log Space "Payment" có `api.log` và `worker.log`
- **THEN** Focus Tab chỉ liệt kê dòng `ERROR` của cả `api.log` lẫn `worker.log`, còn Main View không đổi

#### Scenario: File View có Filter riêng
- **WHEN** Log Space "Payment" đang lọc `level` = `ERROR` và người dùng mở File View `api.log`
- **THEN** File View `api.log` không có Filter nào, và đặt Filter trong File View không làm đổi Filter của "Payment"

#### Scenario: Marker dùng chung giữa các view
- **WHEN** người dùng đặt Marker trên dòng 42 của `api.log` trong File View
- **THEN** dòng đó cũng có Marker trong Log Space "Payment"

#### Scenario: Khôi phục sau khởi động lại
- **WHEN** Log Space "Payment" có Filter `level` = `ERROR`, Time Range 10:00–10:05 và Marker, rồi người dùng thoát và mở lại app
- **THEN** Filter, Time Range và Marker được khôi phục, ô Search trống, và Search History vẫn có các lần Search trước

#### Scenario: Tạm dừng không được giữ
- **WHEN** Filter của "Payment" đang tạm dừng khi người dùng thoát app
- **THEN** sau khi mở lại, Filter của "Payment" được áp dụng

## ADDED Requirements

### Requirement: Filter chỉ thu hẹp Focus, trên các dòng đã giữ
Filter SHALL chỉ quyết định dòng nào trong các dòng đã giữ (trong Scope) được Bottom View liệt kê. Filter SHALL NOT bao giờ ẩn dòng khỏi Main View, kể cả khi điều kiện được đặt từ Main View. Dòng ngoài Scope không được giữ nên SHALL NOT bao giờ được Bottom View liệt kê. Danh sách giá trị của một cột trong Filter SHALL chỉ lấy từ các dòng đã giữ.

#### Scenario: Đặt Filter từ Main View
- **WHEN** người dùng chọn "Focus on module “DB”" trên một ô của Main View
- **THEN** Main View vẫn hiện mọi dòng trong Scope, còn Focus Tab chỉ liệt kê dòng module `DB`

#### Scenario: Dòng ngoài Scope không vào Focus
- **WHEN** Scope ẩn tag `chatty` và Filter giữ `level` = `WARN`
- **THEN** Focus Tab không liệt kê dòng `chatty` nào, kể cả dòng `chatty` mức `WARN`

### Requirement: Focus on từ một ô
"Focus on <cột> “<giá trị>”" của Line Menu SHALL đặt giá trị đó ở Show trong Filter của view chứa ô, thêm cột vào mục Filter khi chưa có, áp dụng lại Filter khi đang tạm dừng, và mở Bottom View khi nó đang ẩn. Khi giá trị đã ở Show, mục SHALL ghi "Stop focusing on <cột> “<giá trị>”" và đặt về Off. Thao tác SHALL NOT mở context sidebar khi nó đang đóng, SHALL báo một thông báo ngắn, và ⌘Z SHALL đưa Filter về như trước.

#### Scenario: Focus vào một pid
- **WHEN** người dùng chuột phải lên ô `pid` = `4127` rồi chọn "Focus on pid “4127”"
- **THEN** Bottom View mở và chỉ liệt kê dòng của pid `4127`, còn Main View không đổi

#### Scenario: Undo
- **WHEN** người dùng vừa chọn "Focus on pid “4127”" rồi nhấn ⌘Z
- **THEN** Filter trở lại như trước thao tác
