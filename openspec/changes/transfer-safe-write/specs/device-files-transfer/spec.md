## MODIFIED Requirements

### Requirement: Nơi lưu khi download
Settings SHALL có "Download folder", mặc định `~/Downloads`. Download nhanh (nút trên thanh công cụ, ⋯ › Download) SHALL lưu vào thư mục con mang tên Device trong Download folder (`<Download folder>/<tên Device>/`, tạo khi cần) mà không hỏi, và khi tên đã có trong thư mục con đó SHALL đặt `<tên> (1).<đuôi>`, hoặc số kế tiếp, như trình duyệt. Tên Device SHALL được đổi thành tên thư mục hợp lệ trên mọi hệ điều hành (ký tự không dùng được trong tên file thành `-`). "Download to…" SHALL mở hộp chọn thư mục của hệ điều hành rồi lưu thẳng vào thư mục được chọn, không thêm thư mục con.

#### Scenario: Download nhanh trùng tên
- **WHEN** `~/Downloads/prod-2/app.log` đã có và người dùng tải `app.log` từ "prod-2"
- **THEN** file được lưu thành `~/Downloads/prod-2/app (1).log`

#### Scenario: Hai Device cùng tên file
- **WHEN** người dùng tải `app.log` từ "prod-1" rồi từ "prod-2"
- **THEN** hai file nằm ở `~/Downloads/prod-1/app.log` và `~/Downloads/prod-2/app.log`

#### Scenario: Đổi Download folder
- **WHEN** người dùng đặt Download folder là `~/work/logs` rồi tải `app.log.1` từ "prod-2"
- **THEN** file được lưu ở `~/work/logs/prod-2/app.log.1`

#### Scenario: Download to… không thêm thư mục con
- **WHEN** người dùng chọn Download to… và chọn `~/Desktop`
- **THEN** file được lưu ở `~/Desktop/app.log`

## ADDED Requirements

### Requirement: Upload không làm hỏng file đang có
Upload SHALL ghi vào một file tạm ẩn trong thư mục đích (`.<tên>.<ngẫu nhiên>.part`) và chỉ đổi tên nó thành tên thật khi đã ghi đủ. Khi Overwrite, file cũ SHALL còn nguyên cho tới lúc đó; SHALL dùng `posix-rename@openssh.com` khi server có, nếu không thì đổi tên file cũ sang tên tạm, đổi tên file mới, rồi xoá file cũ, và trả file cũ về nếu bước đổi tên file mới lỗi. Cancel, lỗi hay mất kết nối SHALL chỉ xoá file tạm. Khi đích là symlink, file SHALL được ghi vào nơi link trỏ tới. Khi không tạo được file tạm mà đích đã có và ghi được, hoặc khi file bị thay thuộc owner khác, upload SHALL ghi thẳng vào đích và dòng Transfer SHALL ghi "written in place".

#### Scenario: Huỷ khi đang ghi đè
- **WHEN** người dùng Overwrite `nginx.conf` rồi bấm Cancel khi Transfer mới chạy được một nửa
- **THEN** `nginx.conf` trên Device vẫn là file cũ, và không còn file `.part` nào

#### Scenario: Mất kết nối giữa chừng
- **WHEN** kết nối tới Device mất khi đang upload `app.jar` đè lên bản cũ
- **THEN** `app.jar` trên Device vẫn là bản cũ đầy đủ

#### Scenario: Server không đọc phải file dở
- **WHEN** một chương trình trên Device đọc `config.yaml` trong lúc nó đang được upload
- **THEN** chương trình đọc được bản cũ đầy đủ hoặc bản mới đầy đủ

#### Scenario: Ghi đè qua symlink
- **WHEN** `/etc/app/current.yaml` là symlink tới `v2.yaml` và người dùng Overwrite `current.yaml`
- **THEN** `v2.yaml` được thay, và `current.yaml` vẫn là symlink

### Requirement: Giữ giờ sửa và quyền
Upload và download SHALL giữ giờ sửa của file nguồn trên file đích; khi chép cả thư mục, các thư mục con cũng SHALL giữ giờ sửa. Upload SHALL đặt quyền của file mới bằng quyền của file local trên macOS và Linux; trên Windows file mới SHALL lấy quyền mặc định của server. Overwrite SHALL giữ quyền của file bị thay. Không đặt được giờ hay quyền SHALL NOT làm Transfer thất bại.

#### Scenario: Log tải về giữ thứ tự thời gian
- **WHEN** người dùng tải `app.log.1` (sửa lúc 09:00) và `app.log.2` (sửa lúc 08:00) về
- **THEN** cột Modified của hai file trên máy là 09:00 và 08:00

#### Scenario: Script giữ quyền chạy
- **WHEN** người dùng upload `deploy.sh` có quyền `rwxr-xr-x` từ macOS lên một thư mục chưa có file đó
- **THEN** `deploy.sh` trên Device có quyền `rwxr-xr-x`

#### Scenario: Ghi đè giữ quyền cũ
- **WHEN** `secret.env` trên Device có quyền `rw-------` và người dùng Overwrite nó bằng một file local có quyền `rw-r--r--`
- **THEN** `secret.env` sau khi ghi vẫn có quyền `rw-------`

### Requirement: Tên file khi upload từ Windows
Tên file hay thư mục trên Device SHALL là tên cuối của đường dẫn local, dù đường dẫn dùng `\` hay `/`. File thả vào từ Explorer SHALL được đọc đúng đường dẫn, kể cả ổ đĩa (`file:///C:/…`) và thư mục mạng (`file://host/share/…`).

#### Scenario: Upload từ Windows
- **WHEN** người dùng trên Windows upload `C:\Users\me\logs\app.log` lên `/var/log/api/`
- **THEN** file trên Device là `/var/log/api/app.log`

#### Scenario: Thả thư mục từ Explorer
- **WHEN** người dùng trên Windows thả thư mục `D:\build\conf` lên Files đang ở `/srv/app/`
- **THEN** cây được chép vào `/srv/app/conf/`
