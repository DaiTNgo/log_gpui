# row-order Specification

## Purpose
Row Order của Log Space: thứ tự các row (Received, Time, File, Auto), Late Line, Rotation Chain và cách các phần đọc thời gian hoạt động khi row không theo thứ tự thời gian. Tạo khi archive change row-order.

## Requirements

### Requirement: Row Order của Log Space
Mỗi Log Space SHALL có một Row Order quyết định thứ tự các row trong Main View, trong File View của nó và trong Focus Tab của nó. Các giá trị:
- **Received**: theo thứ tự app nhận dòng. Chỉ có ở Live Log Space.
- **Time**: gộp theo timestamp.
- **File**: hết file này tới file kia theo thứ tự file của Log Space, mỗi file giữ thứ tự dòng của nó.
- **Auto**: mỗi Rotation Chain theo File, rồi gộp theo Time với các file khác. Chỉ có ở Static Log Space.

Row Order SHALL đổi được qua mục "Order" trong menu của Log Space, với các nhãn "As received", "By time", "By file" và "Auto". Log Space chỉ có một file (một Rotation Chain tính là nhiều file) SHALL NOT hiện mục Order. Row Order đã chọn SHALL được lưu cùng Log Space qua các lần mở app.

#### Scenario: Mặc định của Live Log Space
- **WHEN** người dùng mở Live Log Space mới có `prod-1:app.log` và `prod-2:worker.log`
- **THEN** Row Order là Received, và menu Order đánh dấu "As received"

#### Scenario: Mặc định của Static Log Space
- **WHEN** người dùng mở Static Log Space mới có `api.log` và `worker.log`
- **THEN** Row Order là Auto

#### Scenario: Nhớ qua lần mở app
- **WHEN** người dùng chọn "By time" cho Live Log Space "api-prod", thoát app rồi mở lại "api-prod"
- **THEN** Row Order vẫn là Time

#### Scenario: Một file
- **WHEN** Log Space chỉ có `api.log`
- **THEN** menu Log Space không có mục Order

### Requirement: Received xếp theo tick
Khi Row Order là Received, các dòng app nhận trong cùng một lần cập nhật của Live Log Space (một tick) SHALL được sắp với nhau theo timestamp gốc, không cộng Clock Offset, rồi SHALL được thêm vào cuối, sau mọi row đã có. Một dòng mới SHALL NOT được chèn vào giữa các row đã có. Dòng không có timestamp riêng SHALL đi liền sau dòng cha của nó. Hai dòng cùng timestamp SHALL theo thứ tự file của Log Space, rồi theo số dòng.

#### Scenario: Device gửi chậm
- **WHEN** Row Order là Received, `app.log` đã có dòng lúc 10:00:02, và tick sau mang dòng lúc 10:00:01.500 của `worker.log`
- **THEN** dòng của `worker.log` nằm sau dòng 10:00:02 của `app.log`, ở cuối list

#### Scenario: Trong cùng một tick
- **WHEN** Row Order là Received và một tick mang `app.log` lúc 10:00:03 và `worker.log` lúc 10:00:02.900
- **THEN** dòng của `worker.log` đứng trước dòng của `app.log`, và cả hai nằm sau mọi row đã có

### Requirement: Thứ tự nhận được ghi lại
Live Log Space SHALL luôn ghi lại thứ tự các dòng đến, kể cả khi Row Order là Time, để chuyển về Received thì vẫn có đúng thứ tự đó. Thứ tự này SHALL được cắt cùng Live Window, SHALL được giữ khi tab Dormant, và SHALL mất khi đóng tab cuối của Log Space. Pause SHALL NOT đổi thứ tự, và các dòng chờ khi Resume SHALL được thêm theo thứ tự chúng đến.

#### Scenario: Chuyển qua lại
- **WHEN** Live Log Space ở Received nhận dòng trong 5 phút, người dùng chuyển sang "By time" rồi chuyển về "As received"
- **THEN** các row trở lại đúng thứ tự như trước khi chuyển

#### Scenario: Cắt Live Window
- **WHEN** Row Order là Received và `app.log` vượt Live Window nên các dòng cũ nhất của nó bị bỏ
- **THEN** chỉ các row đó biến mất, và các row còn lại giữ nguyên thứ tự

### Requirement: Đổi Row Order khi đang đọc
Khi người dùng đổi Row Order lúc Follow tắt, view SHALL giữ dòng log đang hiện ở đầu view và dòng đang chọn, dù các row đó đổi số thứ tự. Khi Follow bật, view SHALL ở row mới nhất của thứ tự mới.

#### Scenario: Giữ dòng đang đọc
- **WHEN** Follow tắt, dòng đang chọn là dòng 120 của `worker.log` ở row 300, và người dùng chuyển từ "As received" sang "By time"
- **THEN** dòng 120 của `worker.log` vẫn được chọn và vẫn hiện trong view, ở row mới của nó

### Requirement: Clock Offset chỉ ở Time
Clock Offset và công tắc "Times as in the file" SHALL chỉ hiện khi Row Order là Time. Khi Row Order khác Time, Clock Offset SHALL NOT ảnh hưởng thứ tự, Time Range, Go to Time, Time Delta hay giờ hiển thị, và giá trị đã đặt SHALL được giữ để áp lại khi quay về Time.

#### Scenario: Received
- **WHEN** `prod-2` có Clock Offset +1.20s và Row Order là Received
- **THEN** Sources không hiện Clock Offset, và ô TIMESTAMP của dòng `prod-2` hiện giờ gốc trong file, không có `+1.20s`

#### Scenario: Quay về Time
- **WHEN** người dùng chuyển Log Space đó sang "By time"
- **THEN** Clock Offset +1.20s hiện lại và được áp như trước

### Requirement: Late Line
Khi Row Order khác Time, một dòng có timestamp riêng sớm hơn timestamp lớn nhất của mọi row phía trên nó SHALL là Late Line. Ô TIMESTAMP của Late Line SHALL hiện chữ mờ kèm ký hiệu ↩. Tooltip của ô SHALL ghi nó sớm hơn bao lâu so với timestamp lớn nhất phía trên. Continuation Line SHALL NOT là Late Line. Khi Row Order là Time, SHALL NOT có Late Line.

#### Scenario: Dòng về trễ
- **WHEN** Row Order là Received, row trên có timestamp lớn nhất là 10:00:02.900, và row mới của `worker.log` có 10:00:01.500
- **THEN** row đó có ô TIMESTAMP mờ kèm ↩, và tooltip ghi "1.40 s earlier than the newest line above"

#### Scenario: Chỗ nối file trong By file
- **WHEN** Row Order là File, `api.log` kết thúc lúc 10:05 và `worker.log` bắt đầu lúc 10:00
- **THEN** các dòng đầu của `worker.log` sớm hơn 10:05 là Late Line

### Requirement: Thời gian khi row không theo thứ tự thời gian
Khi Row Order khác Time, hệ thống SHALL theo các quy tắc sau:
- Go to time SHALL tới row đầu tiên tính từ trên xuống có timestamp bằng hoặc sau thời điểm nhập, và việc tìm SHALL NOT chặn giao diện.
- Giờ sớm nhất và muộn nhất của Log Space (dùng cho phạm vi của Go to time, mốc "-15m" và nhãn giờ của ruler) SHALL là giờ nhỏ nhất và lớn nhất thật của các row, không phải giờ của row đầu và row cuối.
- Các mục Prev, Module và File trong dải Time của Inspector SHALL vẫn so với row phía trên, và SHALL hiện dấu − khi khoảng thời gian âm.
- Time Range SHALL vẫn lọc từng row theo timestamp của nó.

#### Scenario: Go to time
- **WHEN** Row Order là Received, row 10 có 10:05:01, row 11 là Late Line có 10:04:59, và người dùng Go to time 10:05:00
- **THEN** view tới row 10

#### Scenario: Phạm vi giờ
- **WHEN** Row Order là Received, row đầu có 10:00:05, và một Late Line ở giữa có 10:00:01
- **THEN** giờ sớm nhất của Log Space là 10:00:01

#### Scenario: Inspector
- **WHEN** row đang xem là Late Line sớm hơn row phía trên 1.4 giây
- **THEN** mục Prev của dải Time ghi "−1.40 s"

### Requirement: Rotation Chain
Trong Static Log Space, các file có tên đánh dấu là các bản xoay vòng của cùng một file (`<name>`, `<name>.<N>`, `<name>-<YYYYMMDD>`, `<name>-<YYYY-MM-DD>`, có hoặc không có đuôi `.gz`, `.bz2`, `.xz`, `.zst`) SHALL tạo thành một Rotation Chain. Trong chain, file cũ nhất SHALL đứng đầu. Mặc định số càng lớn càng cũ, như logrotate, và file không có số là mới nhất. File có hậu tố ngày SHALL được xếp theo ngày, cũ trước. Chiều đánh số SHALL đổi được cho từng Log Space qua "Rotated files: Higher number is older / Higher number is newer" trong mục Order.

#### Scenario: Chuỗi logrotate
- **WHEN** Static Log Space có `app.log`, `app.log.1` và `app.log.2.gz`, Row Order là Auto
- **THEN** các row đi theo thứ tự `app.log.2.gz`, rồi `app.log.1`, rồi `app.log`, mỗi file theo thứ tự dòng của nó

#### Scenario: Đánh số ngược
- **WHEN** người dùng chọn "Higher number is newer" cho Log Space đó
- **THEN** các row đi theo thứ tự `app.log`, `app.log.1`, `app.log.2.gz`

#### Scenario: Auto với file khác nguồn
- **WHEN** Static Log Space có `api.log`, `api.log.1` và `worker.log`, Row Order là Auto
- **THEN** các dòng của `api.log.1` rồi `api.log` được nối thành một nguồn, và nguồn đó được gộp theo timestamp với `worker.log`
