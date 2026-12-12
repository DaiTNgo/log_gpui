## 1. Kiểm tra hiện trạng

- [x] 1.1 Xác định trong `filter_hl.rs` rule nào thắng khi nhiều rule khớp một hàng (`paint`), và rule đang được lưu ở đâu (Project, Log Space hay cửa sổ)

## 2. Thứ tự và phạm vi

- [x] 2.1 `paint`: duyệt `rules` từ trên xuống, lấy rule đầu tiên đang bật mà khớp
- [x] 2.2 Hàm đổi vị trí một rule; kéo hàng rule trong `right_dock.rs` (tay nắm khi rê chuột), không kéo từ công tắc và nút ×
- [x] 2.3 Lưu và nạp rule theo Project, dùng chung cho mọi Log Space của Project; chuyển rule đang lưu kiểu cũ nếu có
- [x] 2.4 Rule trên cột Log Space không có: hiện mờ kèm tooltip, không tô

## 3. Sửa tại chỗ

- [x] 3.1 Double click chữ của rule mở ô sửa; Enter chạy `parse_rule` giữ id, màu, vị trí, trạng thái; lỗi thì giữ ô mở kèm lý do; Esc và bấm ra ngoài huỷ
- [x] 3.2 Bấm ô màu của rule mở hàng `RULE_COLORS`, chọn thì đổi màu
- [x] 3.3 Tooltip "Double-click to edit" trên chữ của rule
- [x] 3.4 Đưa sửa điều kiện, đổi màu, đổi thứ tự, xoá rule vào Undo

## 4. Test

- [x] 4.1 Test hai rule cùng khớp: rule trên thắng; kéo đổi thứ tự thì màu đổi
- [x] 4.2 Test rule tạo ở một Log Space áp cho Log Space khác cùng Project và còn sau khi mở lại app
- [x] 4.3 Test sửa điều kiện: nhận, huỷ, điều kiện sai giữ ô mở
- [x] 4.4 Test đổi màu tại chỗ
- [x] 4.5 Test hàng rule không có số đếm
- [x] 4.6 Test rule trên cột không có ở Log Space hiện mờ và không tô
- [x] 4.7 Test Undo cho sửa, đổi màu, đổi thứ tự, xoá
- [x] 4.8 Chạy `filter_highlights` của `log_nsh`, không chạy cả bộ

## 5. Tài liệu

- [x] 5.1 Sửa `CONTEXT.md`: Highlight Rule (điều kiện là giá trị cột hoặc Search Expression, thuộc Project, rule trên thắng, sửa tại chỗ)
- [x] 5.2 Chạy `openspec validate highlight-rule-editing`
