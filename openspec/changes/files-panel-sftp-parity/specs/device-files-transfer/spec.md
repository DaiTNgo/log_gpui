## ADDED Requirements

### Requirement: Upload và download thư mục
Thả một thư mục từ máy lên danh sách Device Files, hoặc chọn thư mục trong hộp Upload, SHALL upload cả cây vào thư mục đang xem. Chọn một thư mục rồi Download SHALL tải cả cây. Mỗi thư mục SHALL là một dòng Transfer có tiến độ tổng, ví dụ "api/ → prod-2:/srv/ · 12/40 files · 3.1/9.8 MB". Huỷ dòng đó SHALL huỷ mọi file chưa xong của nó. Symlink tới thư mục SHALL NOT được đi vào. Symlink tới file SHALL được chép thành file.

#### Scenario: Tải cả thư mục log cũ
- **WHEN** người dùng chọn `archive/` (40 file) và bấm Download
- **THEN** một dòng Transfer "prod-2:/var/log/archive/ → ~/Downloads/archive" chạy tới 40/40 files, và cây thư mục được giữ nguyên dưới `~/Downloads/archive`

#### Scenario: Huỷ giữa chừng
- **WHEN** người dùng huỷ Transfer thư mục ở 12/40 files
- **THEN** các file còn lại không được chép, dòng ghi "Cancelled · 12/40 files", và các file đã chép vẫn còn

### Requirement: Hàng đợi Transfer
Mỗi Device SHALL chạy cùng lúc nhiều nhất số file của setting "Files copied at once" (Settings › Live & remote › Devices, từ 1 tới 8, mặc định 4), vì mọi Transfer dùng chung kết nối của Device với Shell và các file đang Follow. Các file còn lại SHALL ghi "Waiting" và tự chạy khi có chỗ trống. Huỷ một file đang chờ SHALL bỏ nó khỏi hàng đợi. Mỗi dòng Transfer SHALL có nút ×: dòng đã xong thì chỉ bỏ dòng đó khỏi danh sách; dòng đang chạy hoặc đang chờ thì huỷ trước rồi bỏ dòng. Transfers SHALL NOT có Pause.

#### Scenario: Upload mười file
- **WHEN** người dùng thả 10 file lên Files, với "Files copied at once" là 4
- **THEN** 4 Transfer đang chạy, 6 Transfer ghi "Waiting"

#### Scenario: Bỏ một dòng
- **WHEN** người dùng bấm × trên một dòng đang ghi "Waiting"
- **THEN** file đó không được chép, và dòng biến khỏi Transfers

### Requirement: Nơi lưu khi download
Settings SHALL có "Download folder", mặc định `~/Downloads`. Download nhanh (nút trên thanh công cụ, ⋯ › Download) SHALL lưu vào Download folder mà không hỏi, và khi tên đã có SHALL đặt `<tên> (1).<đuôi>`, hoặc số kế tiếp, như trình duyệt. "Download to…" SHALL mở hộp chọn thư mục của hệ điều hành rồi lưu vào thư mục được chọn.

#### Scenario: Download nhanh trùng tên
- **WHEN** `~/Downloads/app.log` đã có và người dùng tải `app.log`
- **THEN** file được lưu thành `~/Downloads/app (1).log`

#### Scenario: Đổi Download folder
- **WHEN** người dùng đặt Download folder là `~/work/logs` rồi tải `app.log.1`
- **THEN** file được lưu ở `~/work/logs/app.log.1`

### Requirement: Hỏi khi trùng tên
Khi upload, hoặc khi "Download to…", mà tên đích đã có, Files SHALL hiện dialog nổi "<tên> already exists in <thư mục>" ghi size và giờ sửa của cả bản đang có lẫn bản mới, với Keep both (nút chính, Enter), Overwrite và Skip (Esc), kèm ô "Apply to all" khi lô còn file trùng khác. Overwrite SHALL cần bấm chuột, để Enter không bao giờ ghi đè. Keep both SHALL đặt tên `<tên> (1).<đuôi>`, hoặc số kế tiếp nếu tên đó cũng đã có. Một thư mục trùng tên SHALL được gộp, và các file trùng bên trong được hỏi tiếp. Chưa trả lời thì không file trùng nào được chép, còn các file không trùng vẫn chạy.

#### Scenario: Upload đè config
- **WHEN** người dùng thả `config.yaml` lên `/srv/app/` nơi đã có `config.yaml`, rồi chọn Overwrite
- **THEN** `config.yaml` trên Device được thay bằng file mới

#### Scenario: Giữ cả hai
- **WHEN** người dùng chọn Keep both cho `config.yaml`
- **THEN** file mới được lưu thành `config (1).yaml`

### Requirement: Retry và Show in folder
Dòng Transfer Failed SHALL có Retry: xếp lại chỉ những file lỗi của dòng đó, vào đúng dòng đó. Dòng download đã xong SHALL có "Show in Finder" (Explorer trên Windows), mở thư mục chứa file với file được chọn.

#### Scenario: Thử lại thư mục lỗi một phần
- **WHEN** dòng "archive/" ghi "2 of 40 files failed" và người dùng bấm Retry
- **THEN** chỉ 2 file đó chạy lại, và dòng ghi lại tiến độ

### Requirement: Kéo ra Finder hoặc Explorer
Kéo những dòng đã chọn (hoặc dòng đang kéo, nếu nó chưa được chọn) từ Device Files ra Finder, Explorer hay desktop SHALL tải chúng, kể cả thư mục, vào nơi được thả. Mỗi lần tải SHALL hiện trong Transfers như một download.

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
