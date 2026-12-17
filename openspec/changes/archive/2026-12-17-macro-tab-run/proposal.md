## Why

Terminal Command (macro) là một script chạy trên một Device, không thuộc về Log Space nào. Nhưng khu quản lý của nó (mục Commands ở dock trái và Commands tab) hiện chỉ chạy được khi có một Live Log Space đang mở, vì nó mượn Terminal của Log Space đó; một cú bấm lên một dòng trong danh sách là chạy lệnh trên Device ngay; và không có nơi riêng để xem kết quả khi thử một script.

## What Changes

- **Mục Commands (dock trái): click là sửa, double click là chạy**, giống dòng Device (click mở Settings, double click kết nối). **BREAKING**: trước đây click là chạy.
- Bỏ nút ✎ trên dòng lệnh và mục "Edit" trong menu chuột phải; menu còn Pin / Unpin, "Move to another Set…" và Delete.
- **Commands tab có hai view**, như tab Device: view sửa (form hiện có) và **view kết quả** (mới). Click mở view sửa; double click mở view kết quả và chạy; một nút chuyển qua lại.
- **Kết quả chạy từ khu quản lý hiện trong view kết quả của Commands tab**, tách khỏi Shell của tab Device và khỏi Terminal của Log Space.
- **Khu quản lý tự chọn Device**: một Device chạy được thì chạy thẳng; nhiều thì phải chọn trong danh sách; Command Set có "Runs on" chỉ đưa ra các Device của nó. Device chưa kết nối thì kết nối trước rồi chạy.
- **Không cần Live Log Space đang mở** để chạy từ khu quản lý. **BREAKING**: bỏ các câu "no Live Log Space open…".
- Terminal của Live Log Space không đổi: `/tên` và chip đã ghim chạy trên Device của Terminal đó, không hỏi.

**Ngoài phạm vi:**
- Đưa giá trị từ log vào lệnh (biến `{selection}`, mục trong Selection Menu): đã quyết không làm.
- Chạy trên nhiều Device cùng lúc; hỏi xác nhận trước khi chạy.
- Định dạng `commands.toml`, Command Set, Import / Export, Shortcut của lệnh.
- Terminal chỉ có ở Live Log Space có Device, menu của chip: `terminal-on-device-only`.

## Capabilities

### New Capabilities

- `terminal-command`: cách mở, sửa và chạy một Terminal Command từ khu quản lý; chọn Device; view kết quả của Commands tab.

### Modified Capabilities

(không có)

## Impact

- `crates/log_nsh/src/commands/dock.rs`: `row` (click / double click, bỏ ✎, tooltip), `row_menu` (bỏ "Edit").
- `crates/log_nsh/src/commands/mod.rs`: `run` (không qua Terminal của Log Space), `target`, `live_open`, `why_not`; hàm chọn Device.
- `crates/log_nsh/src/commands/tab.rs`: hai view, nút chuyển, view kết quả, nút Run.
- `crates/log_nsh/src/terminal.rs`: tách phần chạy các bước của một lệnh (`steps_of`, `shell`) để dùng được với nơi nhận kết quả khác Terminal.
- `crates/log_nsh/src/devices/mod.rs`: kết nối rồi chạy.
- `crates/log_nsh/tests/commands.rs` (hoặc file test lệnh hiện có), `terminal.rs`.
- `CONTEXT.md`: Terminal Command, Command Set.
