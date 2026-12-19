## 1. Phím

- [x] 1.1 Xác nhận `u`, `⇧U`, `w`, `⇧W`, `r`, `⇧R` chưa được dùng ở Main View, Bottom View và Inspector (kể cả Focus Find, Terminal, Inspector chọn chữ); nếu trùng, chọn phím khác và sửa spec
- [x] 1.2 Kiểm tra Keymap người dùng đã gán một trong các phím đó cho Command khác: phím của người dùng thắng, mặc định mới không gán; test

## 2. Command

- [x] 2.1 `keymap.rs`: thêm `GoNextWarning`, `GoPrevWarning` ("navigate.next_warning", "navigate.prev_warning"); Shortcut mặc định cho Bookmark, Break, Warning; test bảng phím mặc định không trùng
- [x] 2.2 `palette_ui.rs`: Next/Previous Warning dùng `jump_marked(WARN_MARK, forward)`; thông báo "No warning after/before this line"; không quay vòng
- [x] 2.3 Phím một chữ chỉ chạy khi bàn phím ở Main View hoặc Bottom View, theo cùng đường với `m`, `h`, `b`

## 3. Kiểm tra

- [x] 3.1 Test headless: `u`/`⇧U` qua Bookmark, `r` qua Break trong Live Log Space, `w`/`⇧W` qua dòng WARN, gõ `u` trong ô Search không nhảy
- [x] 3.2 Chạy test của keymap, palette và view navigation
