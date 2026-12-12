## 1. Lệnh nhảy giữa Bookmark

- [x] 1.1 Thêm `GoNextBookmark`, `GoPrevBookmark` vào `Command` trong `crates/log_core/src/keymap.rs` (không có Shortcut mặc định) và vào danh sách của trang Keymap
- [x] 1.2 Viết hàm tìm đầu đoạn Bookmark kế tiếp / trước đó từ một dòng, trên danh sách dòng đã giữ của mọi danh sách Bookmarks của Log Space
- [x] 1.3 Thêm lệnh `navigate.next_bookmark`, `navigate.prev_bookmark` trong `crates/log_nsh/src/palette_ui.rs`, gọi `w.show_line(n)`; hết thì báo "No Bookmark after/before this line"

## 2. Lệnh nhảy giữa Break

- [x] 2.1 Thêm `GoNextBreak`, `GoPrevBreak` vào `Command` và trang Keymap
- [x] 2.2 Viết hàm tìm khoá kế tiếp / trước đó trong `live::Info.breaks` của Log Space đang xem
- [x] 2.3 Thêm lệnh `navigate.next_break`, `navigate.prev_break`, chỉ hiện khi tab là Live Log Space; hết thì báo "No Break after/before this line"
- [x] 2.4 Khi nhảy tới, cuộn sao cho Break phía trên dòng cũng nằm trong tầm nhìn

## 3. Dấu khoảng lặng

- [x] 3.1 Thêm Setting `timeGap` (Number, mặc định 5, đơn vị "s") vào `prefs::DEFS` ở trang Log View, và signal tương ứng để view vẽ lại khi đổi
- [x] 3.2 Viết hàm thuần: từ timestamp của dòng và của dòng có timestamp gần nhất phía trên, ngưỡng, và độ chính xác của timestamp, trả về nhãn hoặc không
- [x] 3.3 Viết hàm định dạng nhãn ("+12.4 s", "+12 s", "+3 m 20 s", "+2 h 05 m", "+1 d 4 h") kèm unit test
- [x] 3.4 Trong `grid.rs`, khi vẽ hàng: bỏ qua Continuation Line, bỏ qua hàng có Break phía trên, lùi tìm dòng có timestamp với giới hạn số dòng
- [x] 3.5 Vẽ vạch mảnh ở mép trên của hàng và nhãn bắt đầu từ Gutter, không đổi chiều cao hàng; kiểm tra ở cả hai mật độ
- [x] 3.6 Bảo đảm Bottom View (`focus_pane.rs`) không vẽ dấu

## 4. Giữ hai hành vi đã có

- [x] 4.1 Test: click vào ô MESSAGE của Main View đặt dòng hiện tại, Inspector và Bottom View đi theo
- [x] 4.2 Test: bắt đầu bôi chọn text trong một ô cũng đặt dòng hiện tại; sửa nếu chưa đúng
- [x] 4.3 Test: Static Log Space mới mở ở dòng 1, không có Follow khi file được ghi thêm

## 5. Test cho phần mới

- [x] 5.1 Test Next/Previous Bookmark: qua cả đoạn trong một lần, hết thì báo và không đổi dòng
- [x] 5.2 Test Next/Previous Break trên Live Log Space; Command không có trong Palette ở Static
- [x] 5.3 Test dấu khoảng lặng: vượt ngưỡng, dưới ngưỡng, qua stack trace, sau Break, ngưỡng 0, đổi ngưỡng áp dụng ngay
- [x] 5.4 Test: Copy lines qua một dòng có dấu không chép nhãn
- [x] 5.5 Chạy các test của `log_nsh` liên quan (điều hướng, live, bookmarks, settings), không chạy cả bộ

## 6. Tài liệu

- [x] 6.1 Thêm thuật ngữ **Time Gap** vào `CONTEXT.md` (phần Lines), ghi rõ nó không phải hàng và khác Break
- [x] 6.2 Quyết Open Question về Shortcut mặc định sau khi xem Shortcut của Next/Previous Error
- [x] 6.3 Chạy `openspec validate main-view-navigation`
