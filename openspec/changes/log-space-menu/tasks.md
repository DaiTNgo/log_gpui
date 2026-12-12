## 1. Bỏ mục trùng với thanh trên

- [x] 1.1 Trong `crates/log_nsh/src/live/ui.rs` (`menu_items`), xoá ba mục Pause/Resume, Clear và Load more; sửa doc comment của hàm
- [x] 1.2 Sửa comment "A Live Log Space has its own: Pause, Clear, Load more, Download…" trong `crates/log_nsh/src/actions.rs`
- [x] 1.3 Xác nhận nút Pause/Clear (`top_buttons`), nút "Load more" và lệnh `live.load_more` trong Command Palette vẫn chạy

## 2. Add files… cho Static Log Space

- [x] 2.1 Thêm cách mở Open Files với đích chọn sẵn (gọi `open_picker()` rồi đặt `pk_into = Some(id)`)
- [x] 2.2 Trong `actions.rs` (`menu_items`), thêm "Add files…" làm mục đầu cho `Target::Space` của Static Log Space; không thêm cho `Target::File` của Log Space nhiều file
- [x] 2.3 Kiểm tra "Add files…" trên một Log Space đang đóng: file thêm vào đúng Log Space đó
- [x] 2.4 Đặt dấu ngăn sau "Add files…" khi nhóm File có mục

## 3. Reconnect và Open Device cho Live Log Space

- [x] 3.1 Thêm `live::retry_space(w, id)` gửi Reconnect cho các file đang mất của Log Space `id`; cho `live::retry(w)` gọi nó với Log Space đang hiện
- [x] 3.2 Thêm mục "Reconnect" cho `Target::Space` khi `info.files` có file `lost`
- [x] 3.3 Thêm mục "Open Device" cho `Target::Space` khi Log Space đọc từ một Device còn trong `w.dev`; hành động là `devices::open(w, name)`
- [x] 3.4 Sắp lại thứ tự menu Live: Follow other files…, Reconnect, Open Device; rồi Download / Save output / Download remote files…, Open in new Log Space, Copy path / Copy command; rồi Rename…, Remove
- [x] 3.5 Quyết Open Question trong design: sửa "Follow other files…" chạy theo id của dòng được bấm

## 4. Test

- [x] 4.1 Sửa danh sách mục mong đợi trong `crates/log_nsh/tests/spaces_sidebar.rs` (Log Space nhiều file, Log Space một file, dòng file)
- [x] 4.2 Thêm test: "Add files…" mở Open Files với đích là Log Space của dòng; dòng file không có mục này
- [x] 4.3 Trong `crates/log_nsh/tests/live.rs`, thêm test: menu Live không có Pause, Resume, Clear, Load more
- [x] 4.4 Thêm test: Reconnect chỉ hiện khi mất kết nối và thử lại ngay; chạy đúng trên Log Space không phải tab đang mở
- [x] 4.5 Thêm test: Open Device mở tab Device; Live Log Space local không có Open Device và Reconnect
- [x] 4.6 Chạy `spaces_sidebar` và `live` của `log_nsh` (không chạy cả bộ test, không cần sshd)

## 5. Tài liệu

- [x] 5.1 Cập nhật `CONTEXT.md` nếu có chỗ mô tả menu của Log Space nhắc Pause, Clear hay Load more
- [x] 5.2 Chạy `openspec validate log-space-menu` và sửa lỗi nếu có
