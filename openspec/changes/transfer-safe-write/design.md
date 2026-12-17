## Context

Sau `files-panel-sftp-parity`, mọi transfer của Files đi qua hàng đợi `xfer.rs`, gọi `Remote::upload` / `device::download_until`. Download đã an toàn: `fs_util::write_whole_with` ghi vào `<tên>.<ngẫu nhiên>.part` cạnh đích rồi rename. Upload (`SshRemote::upload`) thì `sftp.create(remote)` thẳng vào tên thật, và khi Cancel còn `remove_file` chính tên đó. Không chiều nào đặt mtime hay quyền. Người dùng chạy chính trên Windows 11 Cloud PC.

Lỗi Windows: `devices::base` chỉ tách theo `/`. `xfer::upload` gọi `base(&p.display().to_string())` trên đường dẫn local, nên `C:\Users\me\app.log` cho ra nguyên chuỗi, và file lên Device thành `/var/log/C:\Users\me\app.log`. `path_of_uri` cũng biến `file:///C:/x` thành `/C:/x`, không mở được trên Windows.

## Goals / Non-Goals

**Goals:**
- Upload không bao giờ làm mất hay làm hỏng file đang có, kể cả khi Cancel, lỗi, mất mạng.
- Giờ sửa giữ nguyên cả hai chiều; quyền giữ khi upload.
- Download nhanh tách theo Device.
- Tên file đúng khi upload từ Windows.

**Non-Goals:**
- Giữ owner/group khi upload (cần root).
- Giữ quyền khi download về máy này.
- Đổi cách đặt tên download từ Live Log Space (`prod-2-app.log`): thuộc spec khác, giữ như cũ.
- ADB (`adb push`/`pull` thuộc `adb-files`).

## Decisions

### 1. Tên local lấy bằng `Path::file_name`

Mọi chỗ lấy tên của một đường dẫn local (`xfer::upload`, nhãn dòng Transfer, `xfer::file`) dùng `Path::file_name()` thay cho `base(display())`. `base` chỉ còn cho đường dẫn trên Device, luôn dùng `/`. `path_of_uri` trên Windows bỏ `/` đứng trước ký tự ổ đĩa (`/C:/` → `C:/`) và nhận `file://host/share/…` thành `\\host\share\…`. Có unit test cho cả hai, chạy trên mọi hệ điều hành (hàm tách tên nhận cả `\` lẫn `/`).

### 2. Upload qua file tạm ẩn rồi đổi tên

Ghi vào `<dir>.<tên>.<6 ký tự ngẫu nhiên>.part` (bắt đầu bằng dấu chấm, để glob kiểu `*.log` hay `*.conf` trên server không bắt phải). Xong thì đặt mtime và quyền trên file tạm, rồi đổi tên:
- Đích chưa có: `rename(tmp, đích)`.
- Đích đã có (Overwrite): `posix_rename(tmp, đích)` khi server có `posix-rename@openssh.com` (OpenSSH có): thay thế atomic.
- Server không có posix-rename: `rename(đích, <dir>.<tên>.<rand>.old)`, `rename(tmp, đích)`, rồi xoá `.old`. Nếu bước thứ hai lỗi thì đổi `.old` về lại tên cũ. Khoảng không có file chỉ là giữa hai lệnh rename.

Cancel hay lỗi: xoá file tạm; đích không bị đụng tới. Lý do không ghi thẳng như cũ: một Overwrite bị huỷ không được phép làm mất file của người dùng.

Phương án bị bỏ: tên tạm kiểu WinSCP `<tên>.filepart` (không ẩn, glob `app*` vẫn bắt được).

### 3. Đích là symlink

Nếu đích là symlink, file mới được ghi vào chỗ link trỏ tới (dùng `canonicalize`), để rename không thay link bằng file thường. Link hỏng: báo lỗi, không ghi.

### 4. Không tạo được file tạm

Có trường hợp được ghi vào file nhưng không được tạo file trong thư mục (ví dụ file group-writable trong thư mục của root). Khi tạo file tạm bị từ chối mà đích đã có và ghi được, app ghi thẳng như cũ, và dòng Transfer ghi "written in place". Không tự làm vậy trong các lỗi khác.

### 5. Giữ giờ sửa

- Upload: sau khi ghi, `set_metadata` file tạm với `mtime`/`atime` của file local.
- Download: sau rename, `File::set_times` (std) với mtime của file trên Device (đã có trong `FileEntry` hoặc lấy bằng `stat`).
- Thư mục: khi chép cả cây, đặt mtime cho từng thư mục sau khi file của nó xong, từ trong ra ngoài (ghi file vào làm đổi mtime thư mục).
- Lỗi khi đặt giờ không làm transfer thất bại; chỉ ghi log.

### 6. Giữ quyền khi upload

- File mới: mode = mode của file local & 0o7777 (macOS, Linux). Windows không có mode Unix: không gửi mode, server dùng umask.
- Overwrite: mode = mode của file bị thay (đã có trong `FileEntry.mode` khi liệt kê, hoặc `stat` trước khi đổi tên), vì người ta ghi đè config thì muốn giữ quyền cũ.
- Owner/group: không đổi được. Ghi đè bằng rename thì file mới thuộc người upload; ghi chú trong Risks.

### 7. Download nhanh theo Device

Nơi lưu: `<Download folder>/<tên Device>/`, tạo khi cần. Tên Device được làm sạch thành tên thư mục hợp lệ trên mọi hệ điều hành (thay `\ / : * ? " < > |` và ký tự điều khiển bằng `-`, bỏ dấu chấm và khoảng trắng ở cuối). Quy tắc `app (1).log` khi trùng tên áp dụng trong thư mục con đó. "Download to…" không thêm thư mục con. "Show in Finder" mở đúng file trong thư mục con.

## Risks / Trade-offs

- [Rename đổi owner của file bị ghi đè] → Hiếm (cần thư mục ghi được mà file của người khác). Khi `stat` cho thấy owner khác người đang đăng nhập, dùng cách ghi thẳng của Decision 4 thay vì rename, để giữ owner.
- [File `.part` mồ côi khi app bị kill hay mất điện] → Tên ẩn và có đuôi `.part`; Files hiện được file ẩn nên người dùng tự xoá. Không tự dọn.
- [Thêm round trip: stat, setstat, rename] → Vài lần mỗi file, không đáng kể so với chép dữ liệu.
- [Server không có posix-rename] → Có khoảng rất ngắn không có file giữa hai rename.
- [Thư mục con theo Device đổi chỗ file quen thuộc] → Ghi trong note "Saved … as …" như hiện nay.

## Open Questions

- Có cần setting tắt thư mục con theo Device không?

## Implementation notes

- `Remote::upload` keeps its arguments and returns `Wrote` (`Whole` / `InPlace`): SshRemote reads the local file's time and mode itself, so Edit… (files-edit-in-editor) gets the safe write too. Download keeps the remote time in `download_until` (one `stat_many` after the rename). A new `Remote::set_mtime` sets the folders' times after a folder upload.
- Another owner is told by the uid of the `.part` file just made against the target's uid; then the `.part` goes and the file is written in place.
- A file written in place and then cancelled or cut is left as far as it got (it was already emptied); only `.part` files are ever removed.
- The safe-write steps against a real SSH server (posix-rename, the swap fallback, symlinks, another owner) are covered by the hand check (6.1); headless tests run on FakeRemote, which keeps the same promises.
- "Download to…" opens the system folder picker, which headless tests cannot answer; it is the unchanged `to: Some` path.
