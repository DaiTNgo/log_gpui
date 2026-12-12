## 1. Mục Commands

- [x] 1.1 Trong `crates/log_nsh/src/commands/dock.rs` (`row`): một lần bấm gọi `edit`, hai lần bấm gọi chạy trong tab; bỏ nút ✎
- [x] 1.2 Tooltip của dòng: mô tả lệnh và "Click: edit · Double-click: run"; bỏ các câu "click runs it on …" và "no Live Log Space open: click edits"
- [x] 1.3 `row_menu`: bỏ "Edit"
- [x] 1.4 Double click lên lệnh có `why_not`: không chạy, báo lý do ở status bar
- [x] 1.5 Sửa dòng đầu của mục ("N commands · click runs one") cho khớp

## 2. Chạy không qua Terminal của Log Space

- [x] 2.1 Tách từ `terminal.rs` một hàm chạy `Vec<Step>` với nơi nhận kết quả trừu tượng; Terminal dùng lại hàm đó, hành vi không đổi
- [x] 2.2 Điền biến theo Device được chọn (Device Variable, `{device}`, `{user}`), không theo Log Space đang mở
- [x] 2.3 Bỏ qua bước chỉ dành cho Terminal (`/bookmark`, `/clear`) kèm dòng ghi chú; không báo số dòng log mới
- [x] 2.4 `commands::run` cho khu quản lý không còn gọi `live_open`, `bottom::open_on` hay `terminal::run_line`

## 3. Chọn Device và kết nối

- [x] 3.1 Hàm liệt kê Device chạy được cho một lệnh: Device được hỗ trợ, lọc theo "Runs on" của Set
- [x] 3.2 Không Device: ghi lý do; một Device: chạy thẳng; từ hai: danh sách "Run on", Device đang kết nối ở trên, Esc huỷ
- [x] 3.3 Dock hỏi mỗi lần; tab giữ Device đã chọn trong phiên, đổi được từ dòng đầu của view kết quả
- [x] 3.4 Device chưa kết nối: kết nối trước (không mở tab Device, không khởi Shell), hiện trạng thái, Sign-in Prompt và host key trong view kết quả
- [x] 3.5 Đóng tab macro thì `devices::release` kết nối nó đã mở nếu không còn gì dùng

## 4. Commands tab

- [x] 4.1 Thêm trạng thái `view: Edit | Result` cho mỗi Commands tab và nút chuyển trên tab
- [x] 4.2 View kết quả: dòng đầu (tên, Device, trạng thái, Run again, Stop), thân là các bước với dòng lệnh đã điền và output; bôi và chép được; chuột phải Copy, Copy all
- [x] 4.3 Trạng thái "Not run yet" kèm nút Run
- [x] 4.4 Nút Run ở view sửa chuyển sang view kết quả rồi chạy; bỏ câu "No Live Log Space open: open one to run it"
- [x] 4.5 Ô hỏi tham số trong view kết quả; giữ giá trị gần nhất cho Run again
- [x] 4.6 Shortcut của một lệnh khi không có Terminal: mở tab ở view kết quả và chạy

## 5. Test

- [x] 5.1 Test click mở view sửa và không gửi lệnh nào; double click mở view kết quả và chạy
- [x] 5.2 Test menu chuột phải không có "Edit"; dòng không có nút ✎
- [x] 5.3 Test chạy khi không có Log Space nào mở
- [x] 5.4 Test kết quả không ghi vào Shell của tab Device và không ghi vào Terminal của Log Space
- [x] 5.5 Test chọn Device: một, nhiều, huỷ, Set giới hạn, không có Device
- [x] 5.6 Test tab nhớ Device cho Run again; dock hỏi lại
- [x] 5.7 Test kết nối rồi chạy và kết nối thất bại (bằng remote giả của test, không cần sshd)
- [x] 5.8 Test lệnh cần tham số; bước `/bookmark` bị bỏ qua kèm ghi chú; bước lỗi dừng các bước sau
- [x] 5.9 Test Terminal của Log Space: chip và `/tên` chạy trên Device của nó, không hỏi
- [x] 5.10 Sửa các test đang dựa vào "click là chạy" trong mục Commands
- [x] 5.11 Chạy các test lệnh và Terminal của `log_nsh` liên quan, không chạy cả bộ

## 6. Tài liệu

- [x] 6.1 Sửa `CONTEXT.md`: Terminal Command (chạy từ khu quản lý trên Device được chọn, kết quả ở Commands tab), Command Set
- [x] 6.2 Chạy `openspec validate macro-tab-run`
