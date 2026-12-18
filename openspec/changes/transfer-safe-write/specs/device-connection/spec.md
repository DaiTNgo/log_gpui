## MODIFIED Requirements

### Requirement: Upload và download
Với SSH và ADB, Device Files SHALL có Upload và Download (icon kèm chữ), New folder, New file và Delete (icon) trên thanh công cụ. Mỗi dòng SHALL có menu ⋯ gồm Follow in a Log Space, Open a copy, Download, Download to…, Rename…, Copy path, Delete…; với thư mục có thêm Open in Shell. Đổi quyền file SHALL làm trong Shell (`chmod`), Files không có hộp Permissions. Thả file hoặc thư mục từ máy vào danh sách SHALL upload chúng vào thư mục đang xem, thư mục thì upload cả cây. Download SHALL lưu vào thư mục con mang tên Device trong Download folder (mặc định `~/Downloads`, đổi được trong Settings) trừ khi chọn Download to…. Upload và Download to… SHALL hỏi khi tên đích đã có. Delete SHALL hỏi trước khi xoá, và xoá thư mục thì xoá cả bên trong. Với ADB, upload và download SHALL là `adb push` và `adb pull`, và SHALL có nút cài APK. Mỗi Transfer SHALL hiện trong panel Transfers với chiều, tên, tiến độ và tốc độ, có thể huỷ khi đang chạy, có nút × để bỏ một dòng, và "Clear finished" SHALL bỏ các Transfer đã xong. Mỗi Device SHALL chạy cùng lúc nhiều nhất "Files copied at once" file (mặc định 4), các file còn lại ghi "Waiting". Một thư mục SHALL là một dòng Transfer có tiến độ tổng.

#### Scenario: Upload bằng cách thả file
- **WHEN** người dùng thả `build.tar.gz` và `config.yaml` lên Files của "prod-2" đang ở `/var/log/api/`
- **THEN** hai Transfer lên `prod-2:/var/log/api/` hiện ra và chạy

#### Scenario: Tải file log cũ về máy
- **WHEN** người dùng chọn ⋯ › Download ở `app.log.1` của "prod-2"
- **THEN** file được lưu vào `~/Downloads/prod-2/app.log.1` và Transfer ghi "Saved"

#### Scenario: Upload nhiều hơn bốn file
- **WHEN** người dùng thả 6 file lên Files
- **THEN** 4 Transfer chạy, 2 Transfer ghi "Waiting"
