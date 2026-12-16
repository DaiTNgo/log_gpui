## MODIFIED Requirements

### Requirement: Filter và Marker theo view
Hệ thống SHALL giữ một Filter chung cho mỗi Log Space và một Filter riêng cho mỗi File View, cùng Time Range của chúng, trong suốt lúc app chạy, kể cả khi tab của Log Space hay File View bị đóng rồi mở lại. Filter và Time Range SHALL NOT được lưu qua lần khởi động: sau khi mở lại app, mọi Log Space và File View SHALL mở với Filter trống và không có Time Range. Marker SHALL gắn với một dòng của một file, SHALL hiện ở mọi view có dòng đó, và SHALL được lưu qua lần khởi động. Hệ thống SHALL NOT lưu Search Expression, và SHALL NOT có preset hay Template Filter.

#### Scenario: Filter chung của Log Space
- **WHEN** người dùng đặt Filter `level` = `ERROR` trong Log Space "Payment" có `api.log` và `worker.log`
- **THEN** cả dòng của `api.log` lẫn `worker.log` đều chỉ còn `ERROR`

#### Scenario: File View có Filter riêng
- **WHEN** Log Space "Payment" đang lọc `level` = `ERROR` và người dùng mở File View `api.log`
- **THEN** File View `api.log` không có Filter nào, và đặt Filter trong File View không làm đổi Filter của "Payment"

#### Scenario: Marker dùng chung giữa các view
- **WHEN** người dùng đặt Marker trên dòng 42 của `api.log` trong File View
- **THEN** dòng đó cũng có Marker trong Log Space "Payment"

#### Scenario: Đóng rồi mở lại tab trong lúc app chạy
- **WHEN** người dùng đóng tab "Payment" có Filter và Marker rồi mở lại từ sidebar, không thoát app
- **THEN** Filter và Marker vẫn còn và ô Search trống

#### Scenario: Mở lại app
- **WHEN** "Payment" có Filter `level` = `ERROR`, Time Range và một Marker, người dùng thoát rồi mở lại app
- **THEN** "Payment" không có Filter hay Time Range nào, và Marker vẫn còn
