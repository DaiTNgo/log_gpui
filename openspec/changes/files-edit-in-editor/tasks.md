## 1. Phiên Edit

- [ ] 1.1 Thư mục tạm `<data>/edit/<device id>/<đường dẫn>`; dọn khi mở app, trừ file còn thay đổi chưa upload
- [ ] 1.2 Edit…: tải về bằng `Remote::download`, nhớ giờ sửa và kích thước trên server, mở bằng app của máy hoặc setting Editor (không qua shell)
- [ ] 1.3 Theo dõi mỗi giây; đổi và đứng yên 500 ms thì upload; mỗi file một upload cùng lúc, đổi trong lúc upload thì upload thêm một lần
- [ ] 1.4 Upload ghi đè tại chỗ (truncate, không rename) để giữ mode và owner; lỗi thì giữ file tạm và báo
- [ ] 1.5 Edit lần nữa file đang Edit thì chỉ mở lại file tạm

## 2. Xung đột và kết thúc

- [ ] 2.1 `stat` trước mỗi upload; khác thì dialog Overwrite / Keep server's / Save as `name (1).ext`
- [ ] 2.2 Dòng "Editing <tên> · saved <giờ>" trong Transfers, có Stop
- [ ] 2.3 Stop, Disconnect, đóng tab, đóng app: ngừng theo dõi, xoá file tạm; còn thay đổi chưa upload thì hỏi Upload / Discard

## 3. Lệnh mặc định và Settings

- [ ] 3.1 Double-click và Enter trên file là Edit; file nén là Open a copy; file > 20 MB hỏi Open a copy / Edit anyway
- [ ] 3.2 Menu file: Edit… in đậm ở đầu, rồi Open a copy, Follow
- [ ] 3.3 Setting Editor (trống = app mặc định của máy) trong Settings › Live & remote › Devices

## 4. Tests

- [ ] 4.1 Fake Remote: lưu thì upload, quyền giữ nguyên, upload lỗi giữ file tạm
- [ ] 4.2 Xung đột: server đổi thì hỏi, chưa trả lời thì không upload; Save as tạo `name (1).ext`
- [ ] 4.3 Stop xoá file tạm; Stop khi còn thay đổi thì hỏi
- [ ] 4.4 Double-click: file thường Edit, file nén Open a copy, file lớn hỏi
- [ ] 4.5 Chạy chỉ các test liên quan (`cargo test --test <tên>`)

## 5. Wrap up

- [ ] 5.1 Archive sau `files-panel-sftp-parity`; khi archive, cập nhật lệnh mặc định của file trong spec `device-files-browse`
