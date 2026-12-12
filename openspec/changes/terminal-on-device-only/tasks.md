## 1. Điều kiện có Terminal

- [ ] 1.1 Viết `has_terminal(w)`: Live Log Space và `live::device_of(w, id)` có Device; bỏ nhánh của `server(w)` rơi về Device đầu tiên đang kết nối
- [ ] 1.2 `bottom.rs`: hàng tab không có Terminal khi `has_terminal` sai; tab đang mở là Terminal thì chuyển sang Focus
- [ ] 1.3 Bố cục split: không vẽ nửa của Terminal khi `has_terminal` sai, không đổi `Layout.places`
- [ ] 1.4 Cửa sổ riêng của Terminal ghi "This Log Space has no Device to run commands on" khi `has_terminal` sai
- [ ] 1.5 ⌃`, các lệnh "Terminal: …" và "Move Terminal to…" chỉ có khi `has_terminal` đúng; Shortcut của Terminal Command báo cùng câu ở status bar
- [ ] 1.6 Bỏ `StaticOf` và nhánh Static của `Growth` nếu không còn nơi dùng

## 2. Prompt

- [ ] 2.1 Ghi tên Device trước dấu nhắc; cắt giữa khi quá 24 ký tự
- [ ] 2.2 Tên mờ kèm "(offline)" khi Device mất kết nối

## 3. Dòng kết quả

- [ ] 3.1 Giữ `rows` của mỗi lệnh cùng dòng kết quả của nó
- [ ] 3.2 Phần "N new lines in …" bấm được khi N > 0: tới dòng đầu tiên còn được giữ; chuyển tab Log Space nếu cần
- [ ] 3.3 Báo "Those lines are no longer held" khi không còn dòng nào

## 4. Chip và vùng kết quả

- [ ] 4.1 `pins_row`: chuột phải mở menu Run, Edit…, Unpin thay vì bỏ ghim
- [ ] 4.2 "Edit…" mở Commands dock ở lệnh đó; mờ với lệnh có sẵn của app
- [ ] 4.3 Menu chuột phải vùng kết quả: Copy (khi có vùng chọn), Copy all, Clear

## 5. Test

- [ ] 5.1 Test Static và Live local không có tab Terminal, ⌃` không mở gì, Palette không có lệnh dời Terminal
- [ ] 5.2 Test Terminal ở Right: biến mất ở Static, trở về ở Live có Device
- [ ] 5.3 Test prompt ghi tên Device, đổi theo Log Space, "(offline)"
- [ ] 5.4 Test bấm "N new lines": tới dòng đầu, "0 new lines" không bấm được, dòng đã rời Live Window
- [ ] 5.5 Test chuột phải chip mở menu và không bỏ ghim; Unpin; Edit…
- [ ] 5.6 Test menu vùng kết quả: Copy all, Clear, không có Copy khi không bôi
- [ ] 5.7 Test ↑ lấy lại dòng đã gõ, và không có file nào chứa dòng đã gõ
- [ ] 5.8 Sửa các test đang mở Terminal trên Static Log Space
- [ ] 5.9 Chạy `terminal`, `bottom_view` và `live` của `log_nsh` (không chạy cả bộ, không cần sshd)

## 6. Tài liệu

- [ ] 6.1 Sửa `CONTEXT.md`: Terminal (chỉ ở Live Log Space có Device), Terminal Command
- [ ] 6.2 Chạy `openspec validate terminal-on-device-only`
