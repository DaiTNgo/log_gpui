## MODIFIED Requirements

### Requirement: Upload và download
Với SSH và ADB, Device Files SHALL có Upload và Download (icon kèm chữ), New folder, New file và Delete (icon) trên thanh công cụ. Mỗi dòng SHALL có menu ⋯ gồm Follow in a Log Space, Open a copy, Download, Download to…, Rename…, Copy path, Delete…; với thư mục có thêm Open in Shell. Đổi quyền file SHALL làm trong Shell (`chmod`), Files không có hộp Permissions. Thả file hoặc thư mục từ máy vào danh sách SHALL upload chúng vào thư mục đang xem, thư mục thì upload cả cây. Download SHALL lưu vào Download folder (mặc định `~/Downloads`, đổi được trong Settings) trừ khi chọn Download to…. Upload và Download to… SHALL hỏi khi tên đích đã có. Delete SHALL hỏi trước khi xoá, và xoá thư mục thì xoá cả bên trong. Với ADB, upload và download SHALL là `adb push` và `adb pull`, và SHALL có nút cài APK. Mỗi Transfer SHALL hiện trong panel Transfers với chiều, tên, tiến độ và tốc độ, có thể huỷ khi đang chạy, có nút × để bỏ một dòng, và "Clear finished" SHALL bỏ các Transfer đã xong. Mỗi Device SHALL chạy cùng lúc nhiều nhất "Files copied at once" file (mặc định 4), các file còn lại ghi "Waiting". Một thư mục SHALL là một dòng Transfer có tiến độ tổng.

#### Scenario: Upload bằng cách thả file
- **WHEN** người dùng thả `build.tar.gz` và `config.yaml` lên Files của "prod-2" đang ở `/var/log/api/`
- **THEN** hai Transfer lên `prod-2:/var/log/api/` hiện ra và chạy

#### Scenario: Tải file log cũ về máy
- **WHEN** người dùng chọn ⋯ › Download ở `app.log.1`
- **THEN** file được lưu vào `~/Downloads/app.log.1` và Transfer ghi "Saved"

#### Scenario: Upload nhiều hơn bốn file
- **WHEN** người dùng thả 6 file lên Files
- **THEN** 4 Transfer chạy, 2 Transfer ghi "Waiting"

### Requirement: Device Files
Device Files SHALL chỉ có với SSH và ADB. View Files SHALL có ô đường dẫn (ví dụ `/var/log/api/`; Device đã ghi trên tab và status bar), nút lên một thư mục, nút Home và nút làm mới trên thanh công cụ, và danh sách tên, kích thước, giờ sửa, sắp xếp được theo từng cột, cùng các cột Permissions và Owner bật được. Gõ một thư mục rồi Enter SHALL chuyển tới đó; gõ một file SHALL chọn nó; gõ một glob SHALL chọn mọi file khớp và ghi rằng file khớp xuất hiện sau cũng được đọc. Click SHALL chọn một dòng, double-click SHALL mở thư mục hoặc Open a copy file (xem device-files-browse). File nén SHALL ghi "archive" và chỉ mở được bằng "Open a copy". Thanh dưới SHALL ghi những gì sẽ được đọc (chỉ các file đã chọn; thư mục đã chọn chỉ để download, delete hoặc permissions), cho chọn Log Space (Live Log Space mới đặt tên theo Device, hoặc một Live Log Space đang mở), và có Follow cùng "Open a copy" (Remote Copy vào Static Log Space). Với ADB, Device Files SHALL bắt đầu ở `/sdcard/` và luôn có dòng `logcat` ở đầu danh sách.

#### Scenario: Theo dõi hai file
- **WHEN** người dùng ở `/var/log/api/` của "prod-2", chọn `app.log` rồi Cmd-click `worker.log`, chọn "New Live Log Space “prod-2”" rồi bấm Follow
- **THEN** Live Log Space "prod-2" được tạo, theo dõi hai file đó, và Files báo đã theo dõi gì cùng nút Open Log Space

#### Scenario: Gõ glob
- **WHEN** người dùng gõ `/var/log/api/*.log`
- **THEN** `app.log`, `worker.log`, `access.log` được chọn, `app.log.1` và `app.log.2.gz` mờ đi, và thanh dưới ghi "3 files now, and new ones that match"

#### Scenario: Thư mục chọn cùng file
- **WHEN** người dùng chọn thư mục `old/` và `app.log` rồi bấm Follow
- **THEN** chỉ `app.log` được theo dõi
