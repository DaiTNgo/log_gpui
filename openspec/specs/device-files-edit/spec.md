# device-files-edit Specification

## Purpose
TBD - created by archiving change files-edit-in-editor. Update Purpose after archive.
## Requirements
### Requirement: Edit bằng editor của máy
Với SSH, menu của một file SHALL có "Edit…". Edit SHALL tải file vào một thư mục tạm của app, giữ tên và đuôi, rồi mở bằng app mặc định của máy, hoặc bằng lệnh trong setting "Editor" (Settings › Live & remote › Devices) nếu đã đặt. App SHALL NOT có editor hay trình xem file riêng cho việc này. Mở không được SHALL báo lỗi và gợi ý đặt Editor. Edit một file đang Edit SHALL mở lại file tạm, không tải lại.

#### Scenario: Sửa một file config
- **WHEN** người dùng chọn Edit… ở `/srv/app/config.yaml` trên "prod-2"
- **THEN** `config.yaml` mở trong editor mặc định của máy, và Transfers có dòng "Editing config.yaml"

#### Scenario: Editor trong Settings
- **WHEN** setting Editor là `code` và người dùng Edit `deploy.sh`
- **THEN** app chạy `code` với đường dẫn file tạm của `deploy.sh`

### Requirement: Upload khi lưu
Khi file tạm đổi (giờ sửa hoặc kích thước) và đứng yên 500 ms, app SHALL upload nó vào đúng đường dẫn cũ trên Device, ghi đè tại chỗ để giữ quyền và owner. App SHALL NOT chờ editor đóng. Dòng Editing SHALL ghi giờ lần upload cuối, ví dụ "saved 14:02". Upload lỗi SHALL giữ file tạm và báo "Upload failed: <lý do>. Your edit is kept.".

#### Scenario: Lưu trong editor
- **WHEN** người dùng sửa `config.yaml` trong editor và lưu
- **THEN** trong vài giây `config.yaml` trên prod-2 có nội dung mới, quyền vẫn như cũ, và dòng Editing ghi "saved <giờ>"

#### Scenario: Không có quyền ghi
- **WHEN** người dùng lưu `/etc/hosts` mà user không ghi được
- **THEN** Files báo "Upload failed: Permission denied. Your edit is kept.", và file tạm còn nguyên

### Requirement: Xung đột với server
Trước mỗi lần upload, app SHALL kiểm tra file trên Device. Nếu giờ sửa hoặc kích thước khác lúc tải về (hoặc lần upload trước), app SHALL hỏi bằng dialog "<tên> changed on <Device> since you opened it" với Overwrite, Keep server's và Save as `<tên> (1).<đuôi>`. Chưa trả lời thì SHALL NOT upload.

#### Scenario: Người khác đã sửa
- **WHEN** `config.yaml` bị sửa trên server sau khi người dùng mở Edit, rồi người dùng lưu
- **THEN** dialog xung đột hiện ra, và file trên server chưa bị ghi đè

### Requirement: Kết thúc phiên Edit
Dòng Editing trong Transfers SHALL có Stop. Stop, Disconnect, đóng tab Device hoặc đóng app SHALL ngừng theo dõi và xoá file tạm. Nếu còn thay đổi chưa upload, app SHALL hỏi Upload hoặc Discard trước.

#### Scenario: Stop
- **WHEN** người dùng bấm Stop ở dòng "Editing config.yaml" khi mọi thay đổi đã upload
- **THEN** dòng biến mất, file tạm bị xoá, và lưu tiếp trong editor không upload nữa

### Requirement: Double-click là Edit
Double-click hoặc Enter trên một file SHALL là Edit, và Edit… SHALL là mục in đậm đầu menu file. File nén SHALL Open a copy. File lớn hơn 20 MB SHALL hỏi "<tên> is <size>. Open a copy here instead?" với Open a copy (mặc định) và Edit anyway. Follow SHALL NOT đi qua double-click.

#### Scenario: Double-click file config
- **WHEN** người dùng double-click `config.yaml` (2 KB)
- **THEN** `config.yaml` mở trong editor của máy

#### Scenario: Double-click file log lớn
- **WHEN** người dùng double-click `app.log` (1.2 GB)
- **THEN** dialog "app.log is 1.2 GB. Open a copy here instead?" hiện ra, và chưa có gì được tải

