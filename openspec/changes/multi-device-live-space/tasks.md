## 1. Tìm hiểu và quyết định

- [x] 1.1 Tìm mọi chỗ code dựa vào "một Device cho một Live Log Space" (picker, live/mod.rs, supervisor, status bar, terminal, saved.rs) và ghi danh sách vào design.md
- [x] 1.2 Kiểm tra bản hiện tại đọc một session có source trên hai Device thế nào (bỏ qua, lỗi, hay mở được), ghi kết quả vào Migration Plan
- [x] 1.3 Viết ADR "A Live Log Space may follow several Devices, with a manual clock offset per Device"; sửa CONTEXT.md: Live Log Space, L8, L22, rule 52, thêm Clock Offset và Sources

## 2. Mô hình

- [x] 2.1 Mỗi source mang Device của nó; space giữ bảng Device → độ lệch giờ (ms, mặc định 0)
- [x] 2.2 `saved.rs`: lưu Device và độ lệch theo source/space; đọc session cũ với độ lệch 0; test đọc/ghi
- [x] 2.3 Khoá sắp xếp dòng thời gian, Time Range, Go to Time và Time Delta dùng thời gian + độ lệch; TIMESTAMP gốc giữ nguyên; test xếp lại khi đổi độ lệch và khi bật "Giờ như trong file"

## 3. Kết nối

- [x] 3.1 Một supervisor/kết nối cho mỗi Device của space, dùng chung hub kết nối hiện có; đóng tab cuối dùng Device thì trả kết nối
- [x] 3.2 Break "disconnected" và "Reconnecting <Device>" chỉ cho file của Device rớt; test với Device giả (`device/fake.rs`) rớt một trong hai

## 4. Giao diện

- [x] 4.1 Bộ chọn file: bỏ kiểm tra một Device và kiểm tra không trộn local với Device (bỏ lý do "local files only"); file local thuộc nơi "this computer" với độ lệch giờ riêng; tên gợi ý `file@Device` khi trùng
- [x] 4.2 Sources: danh sách, tick ẩn/hiện, trạng thái, nút −/+ độ lệch, "Giờ như trong file", "Add source…"; ⌘Z cho đổi độ lệch
- [x] 4.3 Ô TIMESTAMP hiện độ lệch khi khác 0; status bar ghi Device theo quy tắc tối đa hai tên
- [x] 4.4 Terminal chọn Device theo dòng chọn hoặc hỏi; nhớ lựa chọn; dòng của file local không chọn nơi chạy; space chỉ có file local không có Terminal

## 5. Kiểm tra

- [x] 5.1 Chạy test của các module đã đổi (live, timeline, saved, picker, terminal)
- [ ] 5.2 GUI smoke với hai Device giả: thêm file của Device thứ hai, đặt độ lệch, bật/tắt "Giờ như trong file", rớt một Device
