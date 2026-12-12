## Why

Terminal chạy lệnh trên Device mà Live Log Space đang theo dõi, và báo lệnh đó gây ra bao nhiêu dòng log. Hiện tab Terminal có mặt cả ở Log Space không có Device (nơi nó không chạy được gì), dòng "N new lines" chỉ là chữ, prompt không nói lệnh sẽ chạy ở máy nào, và chuột phải lên một chip lệnh đã ghim bỏ ghim ngay.

## What Changes

- **Tab Terminal chỉ có ở Live Log Space đang theo dõi một Device.** Static Log Space và Live Log Space đọc file local không có tab, không có ⌃`, không có lệnh "Move Terminal to…". **BREAKING**
- **Terminal đang ở Left / Right** biến mất khi chuyển sang Log Space không có Terminal, và trở về đúng chỗ khi quay lại.
- **Bấm "N new lines"** ở dòng kết quả của một lệnh đưa Main View tới dòng đầu tiên lệnh đó gây ra.
- **Chuột phải lên chip lệnh đã ghim mở menu** Run, Edit…, Unpin, thay vì bỏ ghim ngay. **BREAKING**
- **Prompt ghi tên Device** trước dấu nhắc ("prod-2 ›").
- **Menu chuột phải của vùng kết quả**: Copy, Copy all, Clear.
- Lịch sử các dòng đã gõ (↑ ↓) tiếp tục chỉ sống trong phiên, không lưu ra file.

**Ngoài phạm vi:**
- Điền giá trị từ log vào một Terminal Command (bàn ở phần macro).
- Hỏi xác nhận trước khi chạy lệnh; nhiều tab Terminal.
- Định dạng `commands.toml`, Commands dock, Save as command.

## Capabilities

### New Capabilities

- `terminal`: Terminal có ở Log Space nào, prompt, dòng kết quả, chip lệnh đã ghim, vùng kết quả và lịch sử dòng đã gõ.

### Modified Capabilities

(không có)

## Impact

- `crates/log_nsh/src/terminal.rs`: `body`, `pins_row`, `line_view`, `caused`, prompt; bỏ nhánh `StaticOf` nếu không còn dùng.
- `crates/log_nsh/src/bottom.rs`: hàng tab và bố cục split khi Log Space không có Terminal; lệnh "Move Terminal to…" và ⌃` theo ngữ cảnh.
- `crates/log_nsh/src/palette_ui.rs`: lệnh của Terminal chỉ hiện khi có Terminal.
- `crates/log_nsh/tests/terminal.rs`, `bottom_view.rs`, `live.rs`.
- `CONTEXT.md`: Terminal, Terminal Command.
- Làm sau `bottom-view-placement` (dùng Left / Right).
