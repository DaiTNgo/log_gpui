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
- **Hàng đợi Transfer.** Mỗi Device chạy cùng lúc nhiều nhất "Files copied at once" file (Settings, 1 tới 8, mặc định 4), phần còn lại ghi "Waiting". Mỗi dòng có nút ×. Hiện nay mọi file chạy cùng lúc.
- **Chọn nơi lưu.** Có "Download to…" (spec đã có, code chưa làm) và setting "Download folder" (mặc định `~/Downloads`).
- **Hỏi khi trùng tên** lúc upload hoặc "Download to…": Overwrite, Skip, Keep both, kèm ô "Apply to all". Download nhanh vào Download folder vẫn tự đặt tên khác như hiện nay.
- **Kéo file và thư mục từ Files ra Finder hoặc Explorer** để tải về chỗ thả. Phần này cần nsh hỗ trợ kéo ra ngoài app (xem design).
- **New file** trên thanh công cụ: tạo file trống, không ghi đè file đã có.

**C. Hành vi quen thuộc (sau UX review, xem `ux-review.md`)**

Người dùng đến từ Explorer, Finder, WinSCP và MobaXterm. Những chỗ Files đang khác thói quen của họ được đổi lại. Khi Windows và Mac khác nhau thì theo Windows, vì app chạy chủ yếu trên Windows 11.

- **Menu chuột phải hiện tại con trỏ.** Menu từ ⋯ vẫn hiện dưới nút. Chuột phải vào chỗ trống mở menu của thư mục đang xem. Mục mặc định (lệnh của double-click) đứng đầu và in đậm.
- **Sửa tên ngay trên dòng.** Rename, New folder và New file sửa trên dòng của danh sách, không còn ô phía trên. Enter lưu, Esc huỷ.
- **Dialog nổi** cho Delete? và trùng tên, thay cho hộp trong panel đẩy danh sách xuống. Hộp trùng tên ghi size và giờ sửa của cả hai bản.
- **Back và Forward** (Alt+←/→, ⌘[ ⌘]). Lên thư mục cha thì chọn sẵn thư mục vừa rời. Click chỗ trống bỏ chọn.
- **Ô đường dẫn**: chuyển thư mục khi Enter, gợi ý thư mục con khi gõ, Tab hoàn tất tên. Khi không focus thì hiện breadcrumb bấm được từng đoạn.
- **Phím quen thuộc**: gõ chữ để nhảy tới tên, F5/⌘R làm mới, Home/End, PageUp/PageDown, Alt+↑ lên thư mục cha. Ctrl/⌘+Space thêm hoặc bỏ dòng; Space trơn không làm gì. Trên Mac, Backspace (phím delete) không lên thư mục cha.
- **Sort**: Size và Modified bấm lần đầu là giảm dần (lớn nhất, mới nhất trước).
- **Double-click một file là xem, không Follow**: Open a copy (Enter cũng vậy). Follow chỉ qua nút ở thanh dưới và menu. Edit bằng editor của máy là change `files-edit-in-editor`.
- **"Follow logs in it (*.log)"** trong menu thư mục, thay cho "Pick every log in it".
- **Sau review lần hai (7d):** bỏ hộp Permissions… (đổi quyền bằng `chmod` trong Shell; cột Permissions vẫn để xem); Upload và Download có chữ; ⌥Space trên Mac; PageUp/PageDown theo chiều cao danh sách; setting "Follow from Files" (Live Log Space mới, hoặc cái đang mở của Device); Enter trong hộp trùng tên là Keep both; nút × trên từng dòng Transfers; setting "Files copied at once".
- **Transfers**: Retry cho dòng Failed; "Show in Finder/Explorer" cho download đã xong. Download nhanh trùng tên thì đặt `app (1).log` như trình duyệt.

**Không làm:** mở file bằng editor hoặc app mặc định rồi tự upload khi lưu (change `files-edit-in-editor`). ADB chưa có Remote nên các thao tác mới chỉ dành cho SSH.

## Capabilities

### New Capabilities

- `device-files-browse`: sắp xếp, lọc, Home, cột Permissions và Owner, symlink, chọn nhiều, bàn phím, Open in Shell, New file.
- `device-files-transfer`: upload và download thư mục, hàng đợi Transfer, chọn nơi lưu, hỏi khi trùng tên, kéo ra ngoài app, xoá đệ quy.

### Modified Capabilities

- `device-connection`: requirement "Upload và download" đổi (thư mục, hàng đợi, Download folder, Download to…, trùng tên). Requirement "Device Files" đổi (thư mục tick được, Follow và Open a copy chỉ áp dụng cho file đã tick, thanh công cụ thêm Home và New file).

## Impact

- `crates/log_nsh/src/devices/files.rs`: header sắp xếp được, menu cột, ô Filter, chọn nhiều, phím tắt, hộp hỏi khi trùng tên, nguồn kéo ra ngoài.
- `crates/log_nsh/src/devices/mod.rs`: hàng đợi Transfer, transfer thư mục, xoá đệ quy, Open in Shell, Download to…, setting Download folder.
- `crates/log_nsh/src/device/remote.rs`: `FileEntry` thêm `perm`, `owner`, `group`, `link_target`. Trait `Remote` thêm `chmod`, `create_file`, `walk`, `exists`, có cài mặc định trả về "not supported".
- `crates/log_nsh/src/device/ssh.rs` và `crates/log_core/src/remote/session.rs`, `browse.rs`: SFTP session được giữ lại, `list_dir` trả thêm quyền, owner và đích của link.
- `crates/log_nsh/src/device/fake.rs`: Fake Remote có các thao tác mới cho test.
- `crates/log_nsh/src/prefs.rs` và `settings.rs`: lưu cách sắp xếp, các cột đang bật, Download folder.
- nsh-core: kéo file ra ngoài app chưa có ở bản 0.10.0 (`drag_value` chỉ dùng được trong app). Cần thêm vào nsh hoặc chờ nsh có.
- Test: `devices.rs`, `device_downloads.rs`, `device_rename.rs`, `device_shell_folder.rs` và các test mới.
