## Why

Dòng Device trong dock Devices chưa có menu chuột phải. Tạo một Device gần giống Device đang có (prod-1, prod-2, staging) phải nhập lại toàn bộ; lấy địa chỉ của một Device phải mở Settings rồi bôi chép; và xoá một Device phải mở tab của nó, vào Settings, cuộn xuống cuối.

## What Changes

- **Thêm menu chuột phải cho dòng Device** trong dock Devices, với đúng ba mục:
  - **Duplicate**: tạo một Device mới cùng cấu hình, tên "<tên> copy", mở ngay ở Device Settings. Không chép mật khẩu hay passphrase đã lưu.
  - **Copy address**: chép địa chỉ đầy đủ của Device.
  - **Delete Device…**: hỏi lại ngay trên dòng, cùng câu và cùng kết quả với mục Remove của Device Settings.
- Menu **không** có Connect, Disconnect, Cancel, Reconnect hay Settings: double click kết nối, bấm một lần mở Settings, và ngắt kết nối ở status bar của tab Device.

**Ngoài phạm vi:**
- Hành vi bấm và double click (đã đúng; spec vừa được sửa cho khớp).
- Quan hệ giữa kết nối của Device và Live Log Space: không đổi, Live Log Space giữ kết nối của nó.
- Menu trên vùng trống của dock, sắp xếp hay nhóm Device.

## Capabilities

### New Capabilities

(không có)

### Modified Capabilities

- `device-connection`: thêm requirement về menu chuột phải của dòng Device.

## Impact

- `crates/log_nsh/src/devices/dock.rs`: `row` thêm `on_context_menu`, trạng thái hỏi xoá trên dòng.
- `crates/log_nsh/src/devices/mod.rs`: hàm `duplicate(w, name)`; dùng chung `remove` với `settings.rs` (đưa `remove` ra `mod.rs`).
- `crates/log_nsh/src/devices/settings.rs`: gọi `remove` dùng chung.
- `crates/log_nsh/tests/devices.rs` (hoặc file test Device hiện có).
- `CONTEXT.md`: Device (menu của dòng).
