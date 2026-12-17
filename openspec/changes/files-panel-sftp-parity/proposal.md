## Why

Device Files (dock phải của tab Device SSH) hiện chỉ đủ để chọn log rồi Follow: không sắp xếp được, không lọc được, không thấy quyền, không tải hay xoá được cả thư mục, chưa dùng bàn phím được. Vì vậy người dùng vẫn phải mở MobaXterm hoặc WinSCP song song chỉ để quản lý file trên server. Mục tiêu là Files làm được những việc SFTP browser của MobaXterm làm hằng ngày, để một tab Device thay được hẳn công cụ đó. Phần mở file bằng editor rồi tự upload lại không nằm trong change này.

## What Changes

**A. Duyệt và thao tác**

- **Sắp xếp theo cột.** Bấm tiêu đề Name, Size, Modified để sắp xếp, bấm lần nữa để đảo chiều. Thư mục luôn đứng trước. Cách sắp xếp được nhớ.
- **Lọc nhanh.** Ô Filter chỉ thu hẹp danh sách đang hiện theo tên (chuỗi con, không phân biệt hoa thường), không tick gì. Ô này khác glob ở ô đường dẫn, vốn dùng để chọn file để đọc.
- **Nút Home** trên thanh công cụ: về thư mục home của Device.
- **Cột Permissions và Owner** (ví dụ `-rw-r-----`, `deploy:adm`), ẩn mặc định, bật ở menu cột của header. Lựa chọn này được nhớ.
- **Đánh dấu symlink**: icon có mũi tên, tooltip ghi đích của link.
- **Xoá thư mục đệ quy.** Delete trên một thư mục còn file bên trong sẽ xoá cả cây. Câu hỏi xác nhận ghi số file và thư mục sẽ bị xoá.
- **Chọn nhiều và dùng bàn phím.** Thư mục cũng tick được (bằng checkbox của nó). Cmd/Ctrl-click tick thêm hoặc bỏ tick. Shift-click tick cả khoảng. Có phím ↑↓, Space, Enter, Backspace, Delete, F2, ⌘A, Esc, ⌘C.
- **"Open in Shell"** trong menu ⋯ của thư mục và trên thanh công cụ: `cd` Device Shell tới thư mục đó. Đây là chiều ngược lại của "Follow the Shell’s folder".
- **Giữ một SFTP session cho mỗi Device** cho list, mkdir, rename, delete, stat, chmod, thay vì mở một channel mới cho mỗi thao tác.

**B. Truyền file và quyền**

- **Upload và download cả thư mục.** Thả thư mục lên danh sách, chọn thư mục trong hộp Upload, hoặc tick thư mục rồi Download. Mỗi thư mục là một dòng Transfer có tiến độ tổng (số file và số byte), huỷ một lần là huỷ hết.
- **Hàng đợi Transfer.** Mỗi Device chạy tối đa 4 file cùng lúc, phần còn lại ghi "Waiting". Hiện nay mọi file chạy cùng lúc.
- **Chọn nơi lưu.** Có "Download to…" (spec đã có, code chưa làm) và setting "Download folder" (mặc định `~/Downloads`).
- **Hỏi khi trùng tên** lúc upload hoặc "Download to…": Overwrite, Skip, Keep both, kèm ô "Apply to all". Download nhanh vào Download folder vẫn tự đặt tên khác như hiện nay.
- **Kéo file và thư mục từ Files ra Finder hoặc Explorer** để tải về chỗ thả. Phần này cần nsh hỗ trợ kéo ra ngoài app (xem design).
- **Permissions…** trong menu ⋯: hộp thoại rwx cho owner, group, others, có ô octal và tuỳ chọn "Apply to everything inside" cho thư mục.
- **New file** trên thanh công cụ: tạo file trống, không ghi đè file đã có.

**Không làm:** mở file bằng editor hoặc app mặc định rồi tự upload khi lưu (sẽ là một change riêng). ADB chưa có Remote nên các thao tác mới chỉ dành cho SSH.

## Capabilities

### New Capabilities

- `device-files-browse`: sắp xếp, lọc, Home, cột Permissions và Owner, symlink, chọn nhiều, bàn phím, Open in Shell, New file.
- `device-files-transfer`: upload và download thư mục, hàng đợi Transfer, chọn nơi lưu, hỏi khi trùng tên, kéo ra ngoài app, xoá đệ quy, Permissions.

### Modified Capabilities

- `device-connection`: requirement "Upload và download" đổi (thư mục, hàng đợi, Download folder, Download to…, trùng tên). Requirement "Device Files" đổi (thư mục tick được, Follow và Open a copy chỉ áp dụng cho file đã tick, thanh công cụ thêm Home và New file).

## Impact

- `crates/log_nsh/src/devices/files.rs`: header sắp xếp được, menu cột, ô Filter, chọn nhiều, phím tắt, hộp Permissions, hộp hỏi khi trùng tên, nguồn kéo ra ngoài.
- `crates/log_nsh/src/devices/mod.rs`: hàng đợi Transfer, transfer thư mục, xoá đệ quy, Open in Shell, Download to…, setting Download folder.
- `crates/log_nsh/src/device/remote.rs`: `FileEntry` thêm `perm`, `owner`, `group`, `link_target`. Trait `Remote` thêm `chmod`, `create_file`, `walk`, `exists`, có cài mặc định trả về "not supported".
- `crates/log_nsh/src/device/ssh.rs` và `crates/log_core/src/remote/session.rs`, `browse.rs`: SFTP session được giữ lại, `list_dir` trả thêm quyền, owner và đích của link.
- `crates/log_nsh/src/device/fake.rs`: Fake Remote có các thao tác mới cho test.
- `crates/log_nsh/src/prefs.rs` và `settings.rs`: lưu cách sắp xếp, các cột đang bật, Download folder.
- nsh-core: kéo file ra ngoài app chưa có ở bản 0.10.0 (`drag_value` chỉ dùng được trong app). Cần thêm vào nsh hoặc chờ nsh có.
- Test: `devices.rs`, `device_downloads.rs`, `device_rename.rs`, `device_shell_folder.rs` và các test mới.
