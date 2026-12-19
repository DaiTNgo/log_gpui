## ADDED Requirements

### Requirement: Quy tắc Port Forward của SSH Device
Form của SSH Device SHALL có section "Port forwards" liệt kê các quy tắc và nút "Add rule". Mỗi quy tắc SHALL có loại Local, Remote hoặc Dynamic, địa chỉ và port nghe (bind), đích (host và port; Dynamic không có đích), và nhãn tuỳ chọn. Địa chỉ nghe mặc định SHALL là `127.0.0.1` cho Local và Dynamic, và để trống (mặc định của server) cho Remote. Port ngoài 1–65535, hoặc thiếu đích ở Local/Remote, SHALL làm Save bị từ chối với lý do. Địa chỉ nghe khác loopback SHALL hiện cảnh báo "Anyone on your network can use this tunnel" nhưng vẫn lưu được. Quy tắc SHALL được lưu cùng Device; trạng thái bật/tắt SHALL NOT được lưu.

#### Scenario: Thêm quy tắc Local
- **WHEN** người dùng thêm quy tắc Local nghe `8080` tới `db.internal:5432` trên Device "web1" và bấm Save
- **THEN** "web1" có quy tắc "L 127.0.0.1:8080 → db.internal:5432", đang tắt

#### Scenario: Nghe trên mọi địa chỉ
- **WHEN** người dùng đổi địa chỉ nghe của quy tắc thành `0.0.0.0`
- **THEN** form hiện "Anyone on your network can use this tunnel" và Save vẫn được

### Requirement: Bật quy tắc mở tunnel
Mỗi quy tắc SHALL có công tắc riêng, trong form và trong tab của Device. Bật một quy tắc SHALL kết nối Device nếu nó chưa kết nối (cùng đường với Connect: host key, Sign-in Prompt, Route), rồi: Local SHALL nghe ở máy này và mở `direct-tcpip` tới đích cho mỗi kết nối tới; Remote SHALL yêu cầu server nghe (`tcpip-forward`) và nối mỗi kết nối server chuyển về tới đích ở máy này; Dynamic SHALL chạy một SOCKS5 server (không xác thực, chỉ CONNECT) ở máy này và mở `direct-tcpip` tới nơi được yêu cầu. Port ở máy này đã bị dùng SHALL làm quy tắc tắt lại với "Port 8080 is in use". Server từ chối Remote SHALL làm quy tắc tắt lại với lý do của server. Quy tắc lỗi SHALL NOT ảnh hưởng quy tắc khác.

#### Scenario: Local tunnel
- **WHEN** quy tắc "L 127.0.0.1:8080 → db.internal:5432" của "web1" được bật và một chương trình trên máy này nối tới `127.0.0.1:8080`
- **THEN** chương trình đó nói chuyện với `db.internal:5432` như thấy từ "web1"

#### Scenario: Port bận
- **WHEN** một chương trình khác đang nghe `127.0.0.1:8080` và người dùng bật quy tắc Local nghe 8080
- **THEN** công tắc trở về tắt và quy tắc hiện "Port 8080 is in use"

#### Scenario: Dynamic
- **WHEN** quy tắc Dynamic nghe `127.0.0.1:1080` được bật và trình duyệt dùng SOCKS5 `127.0.0.1:1080` mở `http://intranet.local`
- **THEN** trang được tải qua "web1"

### Requirement: Quy tắc bật giữ Device kết nối
Khi có ít nhất một quy tắc bật, hệ thống SHALL giữ kết nối của Device kể cả khi không Log Space nào đọc nó; tắt quy tắc cuối cùng SHALL thả kết nối đó (Device ngắt nếu không gì khác cần nó). Tab của Device SHALL cho biết những quy tắc nào đang giữ nó. Mất kết nối SHALL làm các quy tắc bật hiện "reconnecting" và mở lại khi kết nối lại; Device cần Sign-in Prompt SHALL để các quy tắc ở "waiting for sign-in" tới khi người dùng bấm Retry. Disconnect một Device SHALL tắt mọi quy tắc của nó.

#### Scenario: Không có log nào mở
- **WHEN** quy tắc Local của "web1" bật và người dùng đóng tab log cuối cùng đọc "web1"
- **THEN** "web1" vẫn kết nối và tunnel vẫn chạy

#### Scenario: Tắt quy tắc cuối
- **WHEN** không Log Space nào đọc "web1" và người dùng tắt quy tắc bật cuối cùng của nó
- **THEN** "web1" ngắt kết nối

#### Scenario: Mất kết nối
- **WHEN** kết nối tới "web1" bị mất khi quy tắc Local đang bật
- **THEN** quy tắc hiện "reconnecting", và sau khi "web1" kết nối lại thì `127.0.0.1:8080` lại nhận kết nối

### Requirement: Mọi quy tắc tắt khi app mở
Khi app khởi động, mọi quy tắc Port Forward SHALL ở trạng thái tắt, dù lúc thoát chúng đang bật, và SHALL NOT có Device nào được kết nối vì quy tắc. Thoát app SHALL đóng mọi tunnel.

#### Scenario: Mở lại app
- **WHEN** người dùng thoát app khi quy tắc của "web1" đang bật rồi mở lại app
- **THEN** quy tắc đó tắt và "web1" không tự kết nối
