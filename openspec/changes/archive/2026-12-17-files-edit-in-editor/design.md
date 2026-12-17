## Context

`files-panel-sftp-parity` cho Device Files duyệt, upload, download, xoá, chmod. Double-click file đang là Open a copy (Decision 13 ở change đó). Người dùng muốn double-click để xem và sửa, nhưng không muốn app có editor riêng (nặng). WinSCP ("Edit" với editor ngoài) và MobaXterm ("Open with default text editor") giải bài này bằng cách tải về file tạm, mở bằng editor của máy và upload khi file tạm đổi.

## Goals / Non-Goals

**Goals:** sửa file trên Device bằng editor có sẵn, không mất bản sửa, không ghi đè thay đổi của người khác mà không hỏi, giữ quyền của file.

**Non-Goals:** editor hay viewer trong app; biết khi nào editor đóng; Edit qua ADB; sửa nhiều người cùng lúc theo kiểu merge.

## Decisions

### 1. File tạm giữ tên và đuôi

Đường dẫn: `<thư mục data của log_nsh>/edit/<device id>/<đường dẫn trên server>`. Giữ đuôi để hệ điều hành chọn đúng app. Giữ cả đường dẫn để hai file cùng tên ở hai thư mục không đè nhau, và tiêu đề cửa sổ editor cho biết file nào. Thư mục `edit/` được dọn khi app mở, trừ file còn thay đổi chưa upload.

### 2. Mở bằng app của máy, hoặc lệnh trong Settings

Setting "Editor" trống: `open <file>` (Mac), ShellExecute "open" (Windows), `xdg-open` (Linux). Có giá trị: chạy lệnh đó với đường dẫn file làm tham số cuối. Không chạy qua shell, để đường dẫn có dấu cách không bị tách. Mở lỗi (không có app nào nhận đuôi đó) thì báo và gợi ý đặt Editor.

### 3. Upload khi lưu, không chờ đóng

App kiểm tra giờ sửa và kích thước của file tạm mỗi giây (không thêm thư viện watch). Khi đổi và đứng yên 500 ms (editor lưu theo nhiều bước), app upload. Trong lúc upload mà file đổi tiếp thì upload thêm một lần sau khi xong.

- Cách khác: chờ editor đóng. Bỏ, vì `open` và ShellExecute trả về ngay, và editor dạng tab không kết thúc process. `code --wait` có thể làm tuỳ chọn sau.
- Cách khác: thư viện `notify`. Bỏ trong change này: kiểm tra mỗi giây cho vài file là rẻ, và tránh khác biệt giữa các hệ điều hành (editor lưu bằng cách ghi file mới rồi đổi tên).

### 4. Xung đột với server

Lúc tải về, app nhớ giờ sửa và kích thước trên server. Trước mỗi lần upload, app `stat` lại. Khác thì dialog: "config.yaml changed on prod-2 since you opened it" với Overwrite, Keep server's (tải bản server đè file tạm; editor sẽ tự hỏi reload) và Save as `config (1).yaml`. Sau một lần upload thành công, app nhớ giờ sửa mới.

### 5. Ghi đè tại chỗ

Upload mở file trên server với truncate và ghi vào, không ghi `.tmp` rồi rename, để giữ mode, owner và hard link. Đổi lại, một upload bị ngắt có thể để file dở; app giữ file tạm và báo "Upload failed: … Your edit is kept." để người dùng lưu lại lần nữa.

### 6. Lệnh mặc định của file

Double-click và Enter trên file: Edit. File nén: Open a copy (editor không đọc được). File lớn hơn 20 MB: dialog "app.log is 1.2 GB. Open a copy here instead?" với Open a copy (mặc định) và Edit anyway. Mục in đậm đầu menu file là Edit…, sau đó Open a copy, Follow.

### 7. Một phiên Edit cho mỗi file

Edit lần nữa một file đang Edit thì chỉ mở lại file tạm, không tải lại (giữ thay đổi chưa upload). Phiên ngừng khi Stop, Disconnect, đóng tab Device hoặc đóng app. Ngừng mà còn thay đổi chưa upload thì hỏi Upload / Discard.

## Risks / Trade-offs

- [Editor lưu tạm thời nhiều lần (autosave) làm upload liên tục] → Chờ đứng yên 500 ms, và mỗi file chỉ một upload chạy cùng lúc.
- [File tạm chứa dữ liệu nhạy cảm của server] → Nằm trong thư mục data của app, xoá khi phiên ngừng.
- [App mặc định của máy cho `.log` có thể là Console.app hay Notepad] → Đó là lựa chọn của người dùng; Setting Editor để đổi.
- [Ghi đè tại chỗ bị ngắt để file dở] → Giữ file tạm, báo, cho upload lại.

## Open Questions

- Ngưỡng 20 MB có hợp lý không, hay để trong Settings?
- Có cần "Edit with…" để chọn editor khác cho một lần không?
