## ADDED Requirements

### Requirement: Sắp xếp theo cột
Header của danh sách Device Files SHALL có Name, Size và Modified bấm được. Bấm một cột SHALL sắp xếp theo cột đó tăng dần, và bấm lần nữa SHALL đảo chiều. Cột đang dùng SHALL có mũi tên chỉ chiều. Thư mục SHALL luôn đứng trước file. Khi sắp theo Size, các thư mục SHALL được xếp với nhau theo tên. Cách sắp xếp SHALL được nhớ qua các lần mở app và dùng chung cho mọi Device.

#### Scenario: Sắp theo giờ sửa mới nhất
- **WHEN** người dùng ở `/var/log/api/` bấm Modified hai lần
- **THEN** các thư mục vẫn đứng đầu, rồi đến file sửa gần nhất, và Modified có mũi tên ↓

#### Scenario: Nhớ cách sắp xếp
- **WHEN** người dùng sắp theo Size, đóng app rồi mở lại tab của Device
- **THEN** danh sách vẫn sắp theo Size

### Requirement: Lọc nhanh
Device Files SHALL có ô Filter, mở bằng icon kính lúp ở header hoặc ⌘F khi danh sách có focus. Ô này SHALL chỉ hiện những dòng có tên chứa chuỗi đã gõ, không phân biệt hoa thường. Filter SHALL NOT tick dòng nào và SHALL NOT đổi ô đường dẫn. Esc trong ô Filter SHALL xoá nó, và chuyển sang thư mục khác SHALL xoá Filter. Khi không còn dòng nào khớp, danh sách SHALL ghi "No names contain “<chuỗi>”".

#### Scenario: Lọc trong thư mục log
- **WHEN** người dùng gõ `worker` vào Filter ở `/var/log/api/`
- **THEN** chỉ còn `worker.log` và `worker.log.1`, và không dòng nào được tick

### Requirement: Nút Home
Thanh công cụ của Device Files SHALL có nút icon Home. Bấm Home SHALL chuyển tới thư mục home của Device, tức Home trong Device Settings hoặc `~` của user.

#### Scenario: Về home
- **WHEN** người dùng đang ở `/var/log/api/` và bấm Home
- **THEN** Files liệt kê `/home/deploy/`

### Requirement: Cột Permissions và Owner
Menu cột ở header SHALL cho bật hoặc tắt hai cột Permissions (dạng `drwxr-x---`) và Owner (dạng `deploy:adm`). Cả hai SHALL ẩn mặc định, và lựa chọn SHALL được nhớ. Khi server chỉ gửi uid và gid, cột Owner SHALL hiện số.

#### Scenario: Bật cột Permissions
- **WHEN** người dùng bật Permissions ở menu cột
- **THEN** mỗi dòng có thêm quyền, ví dụ `-rw-r-----` cho `app.log`, và tên dài bị cắt bằng `…` thay vì đè lên cột khác

### Requirement: Symlink
Một symlink SHALL hiện như thứ nó trỏ tới (thư mục mở được, file tick được), với icon có mũi tên nhỏ, và tooltip SHALL ghi "→ <đích>". Link hỏng SHALL hiện mờ, và tooltip SHALL ghi "Broken link → <đích>".

#### Scenario: Link tới file log hiện hành
- **WHEN** `/var/log/api/current.log` là symlink tới `app-2026-12-17.log`
- **THEN** `current.log` có icon link, tick được, và tooltip ghi "→ app-2026-12-17.log"

### Requirement: Chọn nhiều
Thư mục SHALL tick được bằng checkbox của nó. Click vào dòng của thư mục vẫn SHALL mở thư mục. Cmd-click (Ctrl-click trên Windows) SHALL tick hoặc bỏ tick một dòng mà không mở thư mục. Shift-click SHALL tick mọi dòng từ dòng được click gần nhất tới dòng này. Follow và Open a copy SHALL chỉ áp dụng cho các file đã tick. Download, Delete, Permissions… và kéo ra ngoài SHALL áp dụng cho mọi thứ đã tick, kể cả thư mục.

#### Scenario: Tick một khoảng
- **WHEN** người dùng click `app.log` rồi Shift-click `app.log.3`
- **THEN** `app.log`, `app.log.1`, `app.log.2`, `app.log.3` đều được tick

#### Scenario: Thư mục đã tick không được đọc
- **WHEN** người dùng tick thư mục `old/` và file `app.log`
- **THEN** thanh chọn ghi "1 file to read · 1 folder (download, delete)", và Follow chỉ theo dõi `app.log`

### Requirement: Bàn phím trong danh sách
Khi danh sách Device Files có focus, danh sách SHALL có con trỏ dòng và nhận các phím: ↑/↓ di con trỏ; Shift+↑/↓ tick thêm theo hướng di; Space tick hoặc bỏ tick; Enter mở thư mục hoặc tick file; Backspace lên một thư mục; Delete và ⌘⌫ mở hộp Delete…; F2 mở Rename…; ⌘A tick mọi dòng đang hiện; Esc bỏ hết tick; ⌘C copy đường dẫn các dòng đã tick, mỗi đường dẫn một dòng. Các phím này SHALL NOT có tác dụng khi focus đang ở Device Shell, ô đường dẫn hay ô Filter.

#### Scenario: Xoá bằng bàn phím
- **WHEN** danh sách có focus, con trỏ ở `tmp.log`, và người dùng nhấn Delete
- **THEN** hộp "Delete tmp.log from prod-2?" hiện ra, và chưa có gì bị xoá

#### Scenario: Phím không lọt sang Shell
- **WHEN** người dùng đang gõ trong Device Shell và nhấn Backspace
- **THEN** Shell nhận Backspace, và Files không lên thư mục cha

### Requirement: Open in Shell
Với SSH, menu ⋯ của một thư mục và thanh công cụ (cho thư mục đang xem) SHALL có "Open in Shell". Mục này gõ `cd '<thư mục>'` cùng Enter vào Device Shell rồi focus Shell. Dấu `'` trong đường dẫn SHALL được escape. Tooltip SHALL ghi rằng lệnh được gõ vào Shell như người dùng tự gõ.

#### Scenario: cd tới thư mục có dấu cách
- **WHEN** người dùng chọn Open in Shell ở thư mục `/srv/my app/`
- **THEN** Shell nhận `cd '/srv/my app/'` cùng Enter và được focus

### Requirement: New file
Thanh công cụ SHALL có nút icon New file. Nút mở ô tên giống New folder, và Enter SHALL tạo một file trống trong thư mục đang xem. Tên đã có SHALL bị từ chối và ghi "<tên> already exists", không ghi đè.

#### Scenario: Tạo file trống
- **WHEN** người dùng bấm New file, gõ `notes.txt` rồi Enter ở `/home/deploy/`
- **THEN** `notes.txt` (0 B) xuất hiện trong danh sách

### Requirement: Một SFTP session cho các thao tác duyệt
Với một Device SSH đã kết nối, list, mkdir, rename, delete, chmod, tạo file và stat SHALL dùng chung một SFTP session, không mở channel mới cho mỗi lần. Khi session hỏng, app SHALL mở session mới và thử lại thao tác đúng một lần trước khi báo lỗi. Disconnect SHALL đóng session.

#### Scenario: Duyệt nhiều thư mục liên tiếp
- **WHEN** người dùng mở lần lượt 5 thư mục trên một Device
- **THEN** chỉ có một subsystem sftp được mở cho các lần liệt kê đó
