## Why

Trong MobaXterm, kéo một file từ SFTP browser ra Finder hay desktop là tải nó về ngay chỗ thả. Device Files chưa làm được việc này: nsh-core 0.10.0 chỉ nhận file kéo vào app (`on_file_drop`), còn `drag_value` chỉ kéo được giữa các phần trong app. Phần này được tách khỏi `files-panel-sftp-parity` (nhóm 8) để change đó archive được, vì nó phụ thuộc vào nsh.

## What Changes

- Kéo các dòng đang chọn (hoặc dòng đang kéo, nếu nó chưa được chọn) từ Device Files ra Finder, Explorer hay desktop sẽ tải chúng, kể cả thư mục, vào chỗ thả.
- Mỗi lần tải hiện trong Transfers như một download, theo hàng đợi và setting "Files copied at once".
- Thêm vào nsh-core một nguồn kéo file ra ngoài app, hoặc dùng cách dự phòng nếu nsh chưa làm được.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `device-files-transfer`: thêm kéo dòng ra Finder hoặc Explorer.

## Impact

- nsh-core: API kéo file ra ngoài app (`NSFilePromiseProvider` trên macOS, `IDataObject` trên Windows), chưa có ở 0.10.0.
- `crates/log_nsh/src/devices/files.rs`: dòng của Files thành nguồn kéo.
- `crates/log_nsh/src/devices/xfer.rs`: xếp download vào thư mục được thả.
