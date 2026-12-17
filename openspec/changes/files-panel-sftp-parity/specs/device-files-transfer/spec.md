## ADDED Requirements

### Requirement: Upload và download thư mục
Thả một thư mục từ máy lên danh sách Device Files, hoặc chọn thư mục trong hộp Upload, SHALL upload cả cây vào thư mục đang xem. Tick một thư mục rồi Download SHALL tải cả cây. Mỗi thư mục SHALL là một dòng Transfer có tiến độ tổng, ví dụ "api/ → prod-2:/srv/ · 12/40 files · 3.1/9.8 MB". Huỷ dòng đó SHALL huỷ mọi file chưa xong của nó. Symlink tới thư mục SHALL NOT được đi vào. Symlink tới file SHALL được chép thành file.

#### Scenario: Tải cả thư mục log cũ
- **WHEN** người dùng tick `archive/` (40 file) và bấm Download
- **THEN** một dòng Transfer "prod-2:/var/log/archive/ → ~/Downloads/archive" chạy tới 40/40 files, và cây thư mục được giữ nguyên dưới `~/Downloads/archive`

#### Scenario: Huỷ giữa chừng
- **WHEN** người dùng huỷ Transfer thư mục ở 12/40 files
- **THEN** các file còn lại không được chép, dòng ghi "Cancelled · 12/40 files", và các file đã chép vẫn còn

### Requirement: Hàng đợi Transfer
Mỗi Device SHALL chạy tối đa 4 file cùng lúc. Các file còn lại SHALL ghi "Waiting" và tự chạy khi có chỗ trống. Huỷ một file đang chờ SHALL bỏ nó khỏi hàng đợi.

#### Scenario: Upload mười file
- **WHEN** người dùng thả 10 file lên Files
- **THEN** 4 Transfer đang chạy, 6 Transfer ghi "Waiting"

### Requirement: Nơi lưu khi download
Settings SHALL có "Download folder", mặc định `~/Downloads`. Download nhanh (nút trên thanh công cụ, ⋯ › Download) SHALL lưu vào Download folder, và khi tên đã có thì tự đặt tên khác như hiện nay. "Download to…" SHALL mở hộp chọn thư mục của hệ điều hành rồi lưu vào thư mục được chọn.

#### Scenario: Đổi Download folder
- **WHEN** người dùng đặt Download folder là `~/work/logs` rồi tải `app.log.1`
- **THEN** file được lưu ở `~/work/logs/app.log.1`

### Requirement: Hỏi khi trùng tên
Khi upload, hoặc khi "Download to…", mà tên đích đã có, Files SHALL hiện trong panel một hộp "<tên> already exists in <thư mục>" với Overwrite, Skip, Keep both, kèm ô "Apply to all" khi lô còn file trùng khác. Keep both SHALL đặt tên `<tên> (1).<đuôi>`, hoặc số kế tiếp nếu tên đó cũng đã có. Một thư mục trùng tên SHALL được gộp, và các file trùng bên trong được hỏi tiếp. Chưa trả lời thì không file trùng nào được chép, còn các file không trùng vẫn chạy.

#### Scenario: Upload đè config
- **WHEN** người dùng thả `config.yaml` lên `/srv/app/` nơi đã có `config.yaml`, rồi chọn Overwrite
- **THEN** `config.yaml` trên Device được thay bằng file mới

#### Scenario: Giữ cả hai
- **WHEN** người dùng chọn Keep both cho `config.yaml`
- **THEN** file mới được lưu thành `config (1).yaml`

### Requirement: Kéo ra Finder hoặc Explorer
Kéo những dòng đã tick (hoặc dòng đang kéo, nếu nó chưa được tick) từ Device Files ra Finder, Explorer hay desktop SHALL tải chúng, kể cả thư mục, vào nơi được thả. Mỗi lần tải SHALL hiện trong Transfers như một download.

#### Scenario: Kéo một file log ra desktop
- **WHEN** người dùng kéo `app.log` ra desktop
- **THEN** một Transfer tải `app.log` về desktop chạy, và file xuất hiện ở desktop khi xong

### Requirement: Xoá thư mục đệ quy
Delete… trên một thư mục SHALL xoá thư mục cùng mọi thứ bên trong. Hộp xác nhận SHALL ghi số file và thư mục sẽ bị xoá, ví dụ "Delete api/ (128 files, 6 folders) from prod-2? It cannot be undone.". Khi đang xoá, panel SHALL hiện tiến độ và có Cancel. Một file không xoá được SHALL NOT làm dừng phần còn lại, và cuối cùng Files SHALL ghi số mục không xoá được kèm lý do đầu tiên.

#### Scenario: Xoá thư mục còn file
- **WHEN** người dùng chọn ⋯ › Delete… ở `old/` (3 file), rồi bấm Delete
- **THEN** `old/` biến khỏi danh sách

#### Scenario: Một file bị từ chối
- **WHEN** một file trong `old/` không có quyền xoá
- **THEN** các file khác bị xoá, `old/` còn lại, và Files ghi "1 item not deleted: Permission denied"

### Requirement: Permissions
Với SSH, menu ⋯ SHALL có "Permissions…". Mục này mở một hộp có lưới Read/Write/Execute cho Owner, Group, Others và ô octal. Đổi một bên SHALL làm bên kia đổi theo. Với thư mục, hộp SHALL có "Apply to everything inside". Apply SHALL đặt quyền cho mọi dòng đã tick, hoặc cho dòng của menu nếu không có dòng nào được tick. Lỗi SHALL được gom lại thành một dòng báo.

#### Scenario: Cho group đọc file log
- **WHEN** người dùng mở Permissions… ở `app.log` (`600`), tick Group › Read rồi Apply
- **THEN** ô octal ghi `640`, và cột Permissions của `app.log` thành `-rw-r-----`
