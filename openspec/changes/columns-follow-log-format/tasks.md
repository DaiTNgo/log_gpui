## 1. Ghi lại quyết định

- [x] 1.1 Viết ADR mới trong `docs/adr/`: Log Space nhiều file đọc mọi file bằng Log Format của Log Space; file mở riêng dùng format riêng; ghi phương án đã cân nhắc (ánh xạ theo tên cột)
- [x] 1.2 Sửa `CONTEXT.md`: Log Format, Parsed View, Column Header, Source Column

## 2. Log Format của Log Space

- [x] 2.1 Thêm giá trị "Log Format của Log Space" vào dữ liệu lưu của Log Space; nạp và ghi cùng Log Space
- [x] 2.2 Hàm "format đang áp": một file thì của file, từ hai file thì của Log Space
- [x] 2.3 Tách dòng của mọi file trong Log Space nhiều file bằng format đang áp (Static và Live)
- [x] 2.4 Giá trị ban đầu: tạo từ nhiều file, "Add files…" vào Log Space một file, còn một file
- [x] 2.5 Log Space nhiều file đã lưu từ bản trước: nhận format của file đầu tiên
- [x] 2.6 Đổi format của Log Space thì tách lại mọi file qua đường Indexing có tiến độ

## 3. Menu và trình soạn

- [x] 3.1 `actions.rs`: thêm "Log Format…" cho `Target::Space` của Log Space nhiều file; giữ trên Log Space một file và trên dòng file
- [x] 3.2 Trình soạn mở từ dòng file của Log Space nhiều file: dòng ghi chú ở đầu kèm liên kết tới format của Log Space
- [x] 3.3 Chip Log Format ở status bar hiện và mở format đang áp
- [x] 3.4 Dấu cảnh báo trên dòng file khi phần lớn dòng không khớp format của Log Space

## 4. Bộ cột theo Log Format

- [x] 4.1 Đổi `Cols` thành công tắc theo tên cột của format đang áp; chuyển dữ liệu đã lưu (source, level, module) sang dạng mới
- [x] 4.2 `grid.rs` và `focus_pane.rs`: vẽ cột theo thứ tự của format, SOURCE sau TIMESTAMP, Detected Field sau
- [x] 4.3 `right_dock.rs`: mục Columns liệt kê theo format, tên như format đặt; TIMESTAMP và MESSAGE không có công tắc
- [x] 4.4 Mặc định Log Space mới: mọi cột bật; giữ công tắc theo tên khi format đổi
- [x] 4.5 "Show all" ở mục Columns, có Undo
- [x] 4.6 Cột lọc được và cột dùng cho Highlight Rule lấy từ format đang áp; điều kiện trên cột không còn thì hiện mờ

## 5. Test

- [x] 5.1 Test format đang áp: một file, nhiều file, mở riêng một file
- [x] 5.2 Test giá trị ban đầu và chuyển trạng thái (tạo từ hai file, Add files, còn một file)
- [x] 5.3 Test menu: "Log Format…" ở ba loại dòng mở đúng format; đổi format riêng của file không đổi Log Space
- [x] 5.4 Test dòng không khớp giữ text trong MESSAGE; file không có timestamp xếp cuối và có dấu cảnh báo
- [x] 5.5 Test mục Columns và hai view theo thứ tự của format; format không có MODULE
- [x] 5.6 Test Log Space mới bật mọi cột; đổi format giữ công tắc theo tên
- [x] 5.7 Test "Show all" và Undo
- [x] 5.8 Sửa các test của `hide-columns-in-main-view` đang giả định bộ cột cố định và mặc định cũ
- [x] 5.9 Chạy các test của `log_core` và `log_nsh` liên quan tới Log Format, cột và sidebar (không chạy cả bộ)

## 6. Kiểm tra

- [x] 6.1 Chạy `openspec validate columns-follow-log-format`
