## 1. Lưu trữ

- [ ] 1.1 Tạo module history: kiểu `Entry { text, regex }`, danh sách tối đa 20, hàm ghi (trùng thì lên đầu), xoá một mục, xoá hết; kèm unit test
- [ ] 1.2 Đọc và ghi `history.tsv` trong thư mục config (loại, cờ regex, text đã thoát tab và xuống dòng); bỏ qua dòng hỏng
- [ ] 1.3 Thêm hai signal `search` và `find` vào `Ws`, nạp khi khởi động, ghi file khi đổi

## 2. Ghi mục

- [ ] 2.1 Ô Search: ghi khi Enter / ⇧Enter và khi ô mất con trỏ, nếu nội dung khác rỗng và hợp lệ
- [ ] 2.2 Ô Focus Find: ghi theo cùng quy tắc, kèm Regex của Focus Find
- [ ] 2.3 Không ghi khi biểu thức sai cú pháp hay regex không hợp lệ

## 3. Giao diện

- [ ] 3.1 Icon history trong ô Search (`view_bar.rs`), trước công tắc Regex; mờ khi history rỗng
- [ ] 3.2 Icon history trong thanh Focus Find
- [ ] 3.3 Danh sách sổ dưới ô: mới nhất ở trên, dấu `.*` cho mục regex, "No history yet" khi rỗng, "Clear history" ở cuối
- [ ] 3.4 Trong danh sách: ↑ ↓ chọn mục, Enter dùng, Esc và bấm ra ngoài đóng; khi đóng, phím trong ô giữ nghĩa cũ
- [ ] 3.5 Dùng một mục: đặt text và Regex, chạy ngay, đóng danh sách, giữ con trỏ trong ô, đưa mục lên đầu; không đổi Find Filter
- [ ] 3.6 Nút × khi rê chuột lên mục; xoá và giữ danh sách mở
- [ ] 3.7 Thêm lệnh "Search: Show History" và "Focus Find: Show History" vào Keymap và Command Palette, không gán Shortcut
- [ ] 3.8 Kiểm tra ô Search ở độ rộng cửa sổ hẹp nhất

## 4. Test

- [ ] 4.1 Test ghi: Enter, rời ô, không ghi khi đang gõ, không ghi biểu thức sai
- [ ] 4.2 Test trùng và giới hạn 20; cùng text khác Regex là hai mục
- [ ] 4.3 Test mở bằng icon; bấm vào ô không mở; ↓ khi đóng vẫn tới Match kế tiếp
- [ ] 4.4 Test dùng một mục đặt cả Regex; Focus Find không đổi Find Filter
- [ ] 4.5 Test xoá một mục và Clear history chỉ xoá danh sách của ô đó
- [ ] 4.6 Test đọc lại sau khi ghi file (qua lần mở lại) và dùng chung giữa hai Log Space
- [ ] 4.7 Chạy các test của `log_nsh` liên quan (search, focus_pane), không chạy cả bộ

## 5. Tài liệu

- [ ] 5.1 Thêm thuật ngữ **Search History** vào `CONTEXT.md`
- [ ] 5.2 Chạy `openspec validate search-and-find-history`
