## REMOVED Requirements

### Requirement: Một Live Log Space chỉ lắng nghe ở một nơi
**Reason**: Người dùng cần gộp log của nhiều service trên nhiều Device vào một dòng thời gian (quyết định 2026-12-13, change `multi-device-live-space`).
**Migration**: Thay bằng "Live Log Space theo nhiều Device". Session cũ mở như trước: mọi source thuộc Device cũ, độ lệch giờ 0.

## ADDED Requirements

### Requirement: Live Log Space theo nhiều Device
Một Live Log Space SHALL theo dõi, cùng lúc, Local Live File trên máy này và Remote File, Live Glob, Remote Command trên một hay nhiều Device. Các file local SHALL được tính như file của một nơi tên "this computer", có độ lệch giờ như một Device. Bộ chọn file SHALL cho thêm vào bất kỳ Live Log Space nào cả file local lẫn file của bất kỳ Device nào. Mọi file của space SHALL hiện trên cùng một timeline. Live/Pause và Follow SHALL áp cho mọi file của space. Status bar SHALL ghi các Device của space: tên từng Device khi có tối đa hai ("Live · prod-1, prod-2"), số Device khi nhiều hơn ("Live · 3 Devices").

#### Scenario: Thêm file của Device khác
- **WHEN** "checkout-prod" theo `prod-1:/var/log/api/app.log`, và người dùng chọn `prod-2:/srv/payment/app.log` trong bộ chọn file rồi chọn "checkout-prod"
- **THEN** `app.log` của `prod-2` được thêm vào "checkout-prod" với tên gợi ý `app.log@prod-2`, và status bar ghi "Live · prod-1, prod-2"

#### Scenario: Trộn trên một timeline
- **WHEN** "checkout-prod" có file trên `prod-1` và `prod-2`, và cả hai file có dòng mới
- **THEN** dòng mới của cả hai file xuất hiện trên một timeline, theo thời gian đã cộng độ lệch giờ của Device

#### Scenario: Trộn file local với file trên Device
- **WHEN** "local-dev" có `~/app/flutter.log`, và người dùng chọn `prod-1:/var/log/api/app.log` trong bộ chọn file rồi chọn "local-dev"
- **THEN** `app.log` của `prod-1` được thêm vào "local-dev", dòng của cả hai file nằm trên một timeline, và status bar ghi "Live · this computer, prod-1"

#### Scenario: Một Device mất kết nối
- **WHEN** "checkout-prod" theo `prod-1` và `prod-2`, và kết nối tới `prod-2` bị mất
- **THEN** chỉ các file của `prod-2` có Break "disconnected", file của `prod-1` vẫn nhận dòng mới, và status bar ghi "Reconnecting prod-2"

### Requirement: Sources của Live Log Space
Một Live Log Space SHALL có danh sách Sources, mở từ thanh trên của tab, liệt kê mỗi Remote File, Live Glob và Remote Command với: tên, Device, đường dẫn hoặc lệnh, trạng thái kết nối của Device, và độ lệch giờ của Device. Mỗi mục SHALL có một ô tick. Bỏ tick SHALL ẩn các dòng của mục đó khỏi Main View và Bottom View, và SHALL NOT ngừng đọc mục đó. Sources SHALL có "Add source…" mở bộ chọn file với space này được chọn sẵn.

#### Scenario: Ẩn một source
- **WHEN** "checkout-prod" có `api@prod-1`, `payment@prod-2`, `worker@prod-3`, và người dùng bỏ tick `worker@prod-3`
- **THEN** các dòng của `worker@prod-3` không còn trong view, nút Sources ghi "2 of 3", và khi tick lại thì các dòng `worker@prod-3` nhận trong lúc ẩn cũng hiện

### Requirement: Độ lệch giờ của Device
Mỗi Device trong một Live Log Space SHALL có một độ lệch giờ, mặc định 0, đổi bằng nút − và + trong Sources theo bước 100 ms trong khoảng −1 giờ tới +1 giờ, và được giữ cùng space qua lần khởi động lại. Thời gian dùng để xếp dòng trên timeline, Time Range, Go to Time và Time Delta SHALL là thời gian trong file cộng độ lệch của Device. Hệ thống SHALL NOT tự đặt hay tự đổi độ lệch. Khi độ lệch khác 0, ô TIMESTAMP của mỗi dòng từ Device đó SHALL hiện giờ đã chỉnh kèm độ lệch (ví dụ `10:42:07.180 +1.20s`). Sources SHALL có công tắc "Giờ như trong file"; bật nó SHALL hiện và xếp dòng theo giờ trong file, và SHALL NOT xoá độ lệch đã đặt. ⌘Z SHALL hoàn tác lần đổi độ lệch gần nhất.

#### Scenario: Sửa thứ tự gửi/nhận
- **WHEN** đồng hồ `prod-2` chậm 1,2 giây, dòng `payment@prod-2` "authorize start" ghi 10:42:05.980 đứng trước dòng `api@prod-1` "POST /api/checkout" ghi 10:42:07.112, và người dùng bấm + 12 lần cho `prod-2`
- **THEN** dòng "authorize start" hiện `10:42:07.180 +1.20s` và đứng sau dòng "POST /api/checkout"

#### Scenario: Xem giờ gốc
- **WHEN** `prod-2` có độ lệch +1.20s, và người dùng bật "Giờ như trong file"
- **THEN** các dòng của `prod-2` hiện giờ trong file, không có `+1.20s`, được xếp theo giờ đó, và Sources vẫn ghi độ lệch +1.20s

#### Scenario: Độ lệch giữ qua khởi động lại
- **WHEN** người dùng đặt +1.20s cho `prod-2` trong "checkout-prod", thoát app rồi mở lại
- **THEN** khi mở "checkout-prod", `prod-2` vẫn có độ lệch +1.20s

### Requirement: Terminal của Live Log Space nhiều Device
Terminal SHALL NOT chạy lệnh trên máy này; file local không tính là Device khi chọn nơi chạy. Live Log Space chỉ có file local SHALL NOT có Terminal. Trong Live Log Space có đúng một Device (có hoặc không có file local), Terminal SHALL chạy trên Device đó như trước, không hỏi. Trong Live Log Space có từ hai Device, Terminal Command chạy từ Terminal của nó SHALL chạy trên Device của dòng đang chọn. Khi không có dòng nào được chọn, hoặc dòng đang chọn là của một file local, hệ thống SHALL hỏi Device để chạy và SHALL nhớ lựa chọn đó cho Terminal ấy tới khi người dùng chọn một dòng của Device khác.

#### Scenario: Chạy theo dòng chọn
- **WHEN** "checkout-prod" theo `prod-1` và `prod-2`, dòng đang chọn là của `payment@prod-2`, và người dùng chạy `/tail payment` trong Terminal
- **THEN** lệnh chạy trên `prod-2`

#### Scenario: Không có dòng chọn
- **WHEN** "checkout-prod" theo `prod-1` và `prod-2`, không có dòng nào được chọn, và người dùng chạy một Terminal Command
- **THEN** app hỏi chọn `prod-1` hay `prod-2`, và lệnh chạy trên Device được chọn

#### Scenario: Dòng chọn là của file local
- **WHEN** "local-dev" theo `~/app/flutter.log`, `prod-1:/var/log/api/app.log` và `prod-2:/srv/payment/app.log`, dòng đang chọn là của `flutter.log`, và người dùng chạy một Terminal Command
- **THEN** app hỏi chọn `prod-1` hay `prod-2`, và lệnh không chạy trên máy này

#### Scenario: File local và một Device
- **WHEN** "local-dev" theo `~/app/flutter.log` và `prod-1:/var/log/api/app.log`, và người dùng chạy một Terminal Command
- **THEN** lệnh chạy trên `prod-1`, không hỏi
