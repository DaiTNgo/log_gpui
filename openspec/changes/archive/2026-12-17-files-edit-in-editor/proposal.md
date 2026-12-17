## Why

Double-click một file trong Device Files thường là để xem nội dung, và nhiều khi để sửa (một file config, một script). Hiện người dùng phải tải về, mở, sửa, rồi upload lại bằng tay, hoặc dùng vim trong Shell. MobaXterm và WinSCP cho sửa thẳng bằng editor của máy và tự upload khi lưu. App không nên mang editor hay trình render riêng vì sẽ nặng. Chỉ cần mượn editor người dùng đã có.

Change này nối tiếp `files-panel-sftp-parity` (Decision 13: double-click là xem, không Follow) và được archive sau nó.

## What Changes

- **Edit…** trong menu của file: tải file vào một thư mục tạm của app, giữ tên và đuôi, rồi mở bằng app mặc định của máy (`open` trên Mac, ShellExecute trên Windows, `xdg-open` trên Linux), hoặc bằng editor đặt trong Settings.
- **Upload mỗi lần lưu.** App theo dõi file tạm. Mỗi lần nó đổi thì upload lại vào đúng chỗ cũ. App không chờ editor đóng, vì không biết chắc khi nào editor đóng (`open` trả về ngay, VS Code và Notepad++ mở file thành tab).
- **Không mất bản sửa.** Trước khi upload, app kiểm tra file trên server. Nếu nó đã đổi từ lúc tải về thì hỏi Overwrite, Keep server's hay Save as `name (1).ext`. Upload lỗi thì giữ file tạm và báo.
- **Giữ quyền của file**: ghi đè tại chỗ, không ghi file mới rồi đổi tên.
- **Dòng "Editing" trong Transfers**: "Editing config.yaml · saved 14:02", có Stop. Stop, Disconnect hoặc đóng app thì ngừng theo dõi và xoá file tạm (trừ khi còn thay đổi chưa upload được).
- **Double-click và Enter trên file thành Edit**, thay cho Open a copy. File nén và file lớn hơn 20 MB vẫn Open a copy: file lớn thì hỏi "app.log is 1.2 GB. Open a copy here instead?".
- **Setting "Editor"** (Settings › Live & remote › Devices): trống là app mặc định của máy; hoặc một lệnh như `code`, `notepad++`, `subl`.

**Không làm:** editor hay trình xem tích hợp trong app; chờ editor đóng rồi mới upload (`code --wait`); Edit qua ADB (chờ `adb-files` có Remote).

## Capabilities

### New Capabilities

- `device-files-edit`: Edit một file của Device bằng editor của máy, upload khi lưu, xử lý xung đột, dòng Editing, setting Editor, double-click là Edit.

### Modified Capabilities

- `device-files-browse` (khi `files-panel-sftp-parity` đã archive): lệnh mặc định của file đổi từ Open a copy sang Edit.

## Impact

- `crates/log_nsh/src/devices/mod.rs`: phiên Edit theo Device (file tạm, theo dõi, upload, xung đột), lệnh mặc định của file.
- `crates/log_nsh/src/devices/files.rs`: mục Edit… trong menu, dialog xung đột, hỏi khi file lớn.
- `crates/log_nsh/src/devices/xfer.rs`: dòng Transfer kiểu Editing có Stop.
- `crates/log_nsh/src/device/remote.rs`: dùng `download`, `upload`, `stat_many` sẵn có; upload ghi đè tại chỗ.
- `crates/log_nsh/src/prefs.rs`, `settings.rs`: setting Editor.
- Mở file bằng app của máy: dùng lại chỗ app đã gọi hệ điều hành (`os_words.rs` cho nhãn, `actions.rs`).
- Test mới với Fake Remote: upload khi lưu, xung đột, Stop, file lớn, file nén.
