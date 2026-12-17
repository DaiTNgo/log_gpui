## Why

Upload hiện ghi thẳng vào tên đích trên Device: Overwrite cắt file cũ về 0 byte ngay khi bắt đầu, nên Cancel hay mất mạng giữa chừng là mất file gốc, và chương trình trên server có thể đọc phải file mới ghi dở. Cả hai chiều đều không giữ giờ sửa (mtime), nên log tải về sắp theo Modified bị sai thứ tự; upload cũng không giữ quyền, nên script mất `+x`. Download nhanh trộn file của mọi Device vào chung một thư mục. Thêm một lỗi: trên Windows, upload đặt cả đường dẫn local (`C:\Users\…\app.log`) làm tên file trên Device.

## What Changes

- **Sửa lỗi tên file khi upload trên Windows**: tên file trên Device chỉ là tên cuối của đường dẫn local, dù đường dẫn dùng `\` hay `/`; file thả vào từ Explorer (`file:///C:/…`) được đọc đúng đường dẫn.
- **Upload ghi an toàn**: ghi vào một file tạm ẩn cạnh đích, xong mới đổi tên sang tên thật. Cancel hay lỗi chỉ xoá file tạm; file cũ còn nguyên cho tới lúc file mới đã đầy đủ.
- **Giữ giờ sửa** cả khi upload lẫn download (file; thư mục khi chép cả cây).
- **Giữ quyền khi upload**: file mới lấy quyền của file local (macOS, Linux); Overwrite giữ quyền của file bị thay. Trên Windows file mới lấy quyền mặc định của server.
- **Download nhanh vào thư mục con theo Device**: `<Download folder>/<tên Device>/`. "Download to…" vẫn lưu đúng thư mục được chọn.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `device-files-transfer`: nơi lưu download nhanh theo Device; ghi an toàn khi upload; giữ giờ sửa và quyền; tên file upload từ Windows.
- `device-connection`: scenario download của requirement "Upload và download" đổi theo thư mục con của Device.

## Impact

- `crates/log_nsh/src/device/ssh.rs`: `upload` ghi file tạm, đặt mtime và quyền, rồi đổi tên (`posix-rename@openssh.com` khi server có).
- `crates/log_nsh/src/device/remote.rs`: trait `Remote` (upload nhận mtime/mode, hoặc thêm `set_times`), `download_until` đặt mtime file local; `FakeRemote` theo.
- `crates/log_nsh/src/devices/xfer.rs`, `devices/mod.rs`: tên local bằng `Path::file_name`, thư mục con theo Device, giữ mtime thư mục.
- `crates/log_nsh/src/devices/files.rs`: `path_of_uri` trên Windows.
- Không thêm dependency: `std::fs::File::set_times` đủ cho mtime local.
