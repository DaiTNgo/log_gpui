## ADDED Requirements

### Requirement: Đóng và mở lại tab của Live Log Space
Khi tab cuối cùng của một Live Log Space đóng (gồm tab của Log Space và File View của nó), hệ thống SHALL ngừng đọc các file của nó, bỏ Remote Cache của chúng, và trả kết nối tới Device nếu không còn tab nào mở dùng Device đó. Live Log Space SHALL vẫn nằm trên sidebar. Khi mở lại, hệ thống SHALL kết nối lại và đọc từng Remote File từ Starting Time của nó. Remote File đã Gone SHALL NOT quay lại. Live Glob SHALL đọc theo các file đang khớp lúc mở lại, kể cả Stopped Live Glob giữ trạng thái stopped.

#### Scenario: Đóng tab
- **WHEN** Live Log Space "Checkout" đọc `web1:/app/app.log` là tab duy nhất dùng `web1`, và người dùng đóng tab "Checkout"
- **THEN** kết nối tới `web1` đóng, Remote Cache của `app.log` bị xoá, và "Checkout" vẫn trên sidebar với tên mờ và không có chấm xanh

#### Scenario: Mở lại
- **WHEN** người dùng bấm "Checkout" sau khi đã đóng tab của nó
- **THEN** app kết nối lại `web1` và đọc `app.log` từ Starting Time của nó

#### Scenario: File Gone
- **WHEN** "Checkout" có Live Glob `*.log` từng mang `old.log` vào, `old.log` đã Gone, và người dùng đóng rồi mở lại tab "Checkout"
- **THEN** `old.log` không còn trong "Checkout", và các file đang khớp `*.log` được đọc
