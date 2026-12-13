## ADDED Requirements

### Requirement: Dấu có dòng mới
Một tab Live Log Space đang mở nhưng không được xem SHALL hiện dấu "có dòng mới" khi ít nhất một Local Live File hay Remote File của nó dài hơn lúc tab bị rời. Hệ thống SHALL biết điều này chỉ bằng kích thước file, kiểm tra không thưa hơn mỗi 5 giây, và SHALL NOT đọc hay parse dòng nào của tab đó để làm việc này. Dấu SHALL mất khi tab được xem. Tab đã đóng SHALL NOT được kiểm tra.

#### Scenario: File dài ra khi đang xem tab khác
- **WHEN** tab "auth-prod" đang mở nhưng người dùng đang xem tab "checkout-prod", và `prod-4:/var/log/auth/app.log` được ghi thêm dòng
- **THEN** trong vòng 5 giây tab "auth-prod" hiện dấu "có dòng mới", và số dòng đã đọc của "auth-prod" không đổi

#### Scenario: Xem tab
- **WHEN** tab "auth-prod" có dấu "có dòng mới" và người dùng chọn tab đó
- **THEN** dấu mất và tab đọc các dòng mới như rule 44

### Requirement: Watch
Mỗi tab Live Log Space SHALL có công tắc Watch, bật/tắt từ menu chuột phải của tab và từ một nút trên status bar của tab. Tab bật Watch SHALL tiếp tục đọc file của nó khi không được xem, và SHALL NOT thành Warm Tab hay Dormant Tab khi bị rời. Watch SHALL tắt khi tab đóng, và SHALL được giữ cùng tab qua lần khởi động lại. Nhiều nhất 3 tab SHALL bật Watch cùng lúc; bật tab thứ tư SHALL hiện thông báo "Đã đủ 3 tab Watch" và SHALL NOT bật. Tab Static Log Space SHALL NOT có Watch.

#### Scenario: Watch đọc khi không xem
- **WHEN** tab "payments-prod" bật Watch, người dùng chuyển sang "checkout-prod", và `prod-5` ghi 200 dòng mới vào file của "payments-prod"
- **THEN** khi quay lại "payments-prod", 200 dòng đã có sẵn mà không phải đọc bù

#### Scenario: Giới hạn 3
- **WHEN** ba tab đang bật Watch và người dùng bật Watch cho tab thứ tư
- **THEN** app hiện "Đã đủ 3 tab Watch" và tab thứ tư không bật Watch

#### Scenario: Đóng tab tắt Watch
- **WHEN** tab "payments-prod" bật Watch là tab duy nhất dùng `prod-5`, và người dùng đóng tab
- **THEN** app ngừng đọc, trả kết nối tới `prod-5`, và mở lại "payments-prod" từ sidebar thì Watch tắt

### Requirement: Số ERROR mới của tab Watch
Tab bật Watch mà không được xem SHALL đếm các dòng có LEVEL là ERROR đến sau lần cuối tab được xem, và SHALL hiện số đó màu đỏ cạnh dấu Watch khi lớn hơn 0. Số SHALL về 0 khi tab được xem.

#### Scenario: Có ERROR mới
- **WHEN** tab "payments-prod" bật Watch, người dùng đang xem tab khác, và 3 dòng ERROR mới đến
- **THEN** tab "payments-prod" hiện dấu Watch với số 3 màu đỏ, và chọn tab đó thì số mất

### Requirement: Một dấu trên mỗi tab
Mỗi tab SHALL hiện nhiều nhất một dấu bên trái tên, chọn theo thứ tự: dấu Compare cho tab Compare; dấu Watch (kèm số ERROR mới nếu có) cho tab bật Watch; dấu "có dòng mới"; chấm Live cho tab Live Log Space đang được xem. Dấu SHALL NOT làm đổi độ rộng tab khi xuất hiện hay mất.

#### Scenario: Watch thắng có dòng mới
- **WHEN** tab "payments-prod" bật Watch và file của nó có dòng mới trong lúc người dùng xem tab khác
- **THEN** tab "payments-prod" chỉ hiện dấu Watch, không hiện thêm dấu "có dòng mới"
