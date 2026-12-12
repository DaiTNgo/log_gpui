## 1. Menu

- [ ] 1.1 Trong `crates/log_nsh/src/devices/dock.rs`, thêm `on_context_menu` cho `row`: Duplicate, Copy address, dấu ngăn, Delete Device…
- [ ] 1.2 Xác nhận chuột phải không gọi `open_settings` hay `open`

## 2. Duplicate

- [ ] 2.1 Viết `devices::duplicate(w, name)`: chép cấu hình, tên từ `free_name("<tên> copy")`, bỏ dấu "Imported from ~/.ssh/config"
- [ ] 2.2 Xác nhận mật khẩu và passphrase trong Keychain không theo sang bản sao
- [ ] 2.3 Lưu, `reload`, mở tab của bản sao ở Device Settings, không kết nối; báo lỗi như `add_device`

## 3. Copy address

- [ ] 3.1 Chép `d.full()` vào clipboard và báo "Copied …" ở status bar

## 4. Delete Device…

- [ ] 4.1 Chuyển `remove` từ `settings.rs` sang `mod.rs`, dùng chung cho Settings và menu
- [ ] 4.2 Trạng thái hỏi xoá trên dòng: câu "Delete <tên>? This cannot be undone.", nút Delete và Cancel; Esc và bấm ra ngoài là Cancel
- [ ] 4.3 Cắt tên Device ở giữa khi dock hẹp, hai nút luôn hiện

## 5. Test

- [ ] 5.1 Test menu có đúng ba mục và không mở tab
- [ ] 5.2 Test Duplicate: cùng cấu hình, tên mới, mở ở Settings, chưa kết nối; lần hai ra tên khác
- [ ] 5.3 Test Copy address cho Device SSH
- [ ] 5.4 Test Delete: Cancel giữ Device; Delete xoá và đóng tab; cùng kết quả với xoá từ Settings
- [ ] 5.5 Chạy các test Device của `log_nsh` liên quan (không chạy cả bộ, không cần sshd)

## 6. Tài liệu

- [ ] 6.1 Sửa `CONTEXT.md`: Device (bấm mở Settings, double click kết nối, menu chuột phải)
- [ ] 6.2 Chạy `openspec validate device-row-menu`
