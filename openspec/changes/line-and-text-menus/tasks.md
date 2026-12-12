## 1. Line Menu

- [x] 1.1 Trong `crates/log_nsh/src/marks.rs` (`lines_menu`), bỏ mục "Log Format…" và dấu ngăn của nó
- [x] 1.2 Gom các mục "Add to bookmark N" thành menu con "Add to Bookmark" (`MenuItem::submenu`): Bookmark dùng gần nhất ở đầu kèm `⇧B`, rồi theo số và ghi chú; không hiện khi chưa có Bookmark
- [x] 1.3 Xác nhận nhãn "Copy line" / "Copy N lines" và việc chuột phải ngoài Line Selection thay vùng chọn bằng hàng đó
- [x] 1.4 Áp cùng thay đổi cho Line Menu của Bottom View (`focus_pane.rs`) nếu nó dựng menu riêng (không dựng riêng: gọi chung `lines_menu`)

## 2. Selection Menu

- [x] 2.1 Trong `text_menu`, bỏ "Show only rows where…", "Hide rows where…", "Highlight rows where…" và dấu ngăn trước chúng
- [x] 2.2 Xoá `rows_where` và `RowsWhere` nếu không còn nơi gọi; sửa các thông báo status bar liên quan
- [x] 2.3 Trong Inspector, khi vùng chọn có ký tự xuống dòng, menu chỉ còn Copy (không hiện các mục màu rồi báo lỗi)

## 3. Bôi text ở mọi ô

- [x] 3.1 Tách phần "ô chọn được" của `message_cell` (`grid.rs`) thành hàm dùng chung cho mọi ô: `selectable`, `selection_menu`, `on_text_selection_change`
- [x] 3.2 Tính `offset` của mỗi ô từ kết quả tách cột (đoạn của dòng lưu), không tìm bằng chuỗi; giữ cách hiện tại cho MESSAGE nếu đã đúng
- [x] 3.3 Áp cho TIMESTAMP, SOURCE, LEVEL, MODULE, cột từ Log Format và Detected Field ở Main View
- [x] 3.4 Áp cho các ô của hàng ở Bottom View (`focus_pane::row`)
- [x] 3.5 Ô của Continuation Line đang hiện `_` không chọn được
- [x] 3.6 Vẽ Marker và Text Highlight trong các ô đó (hiện chỉ `message_cell` vẽ)
- [x] 3.7 Kiểm tra bằng tay: bấm không kéo ở ô hẹp vẫn đặt dòng hiện tại, không tạo vùng chọn (kiểm bằng test headless `line_and_text_menus`; chưa thử trên app thật)

## 4. ⌘C

- [x] 4.1 ⌘C chép text đang bôi nếu có; nếu không thì chép Line Selection như "Copy lines"

## 5. Test

- [x] 5.1 Test Line Menu: chưa chọn gì, nhiều dòng, chuột phải ngoài vùng chọn, không có "Log Format…", không có "Add to Bookmark" khi chưa có Bookmark
- [x] 5.2 Test menu con "Add to Bookmark" thêm dòng vào đúng Bookmark
- [x] 5.3 Test Selection Menu chỉ còn Copy và nhóm màu; không có ba mục "rows where…"
- [x] 5.4 Test Marker bằng `M` trên text bôi trong ô LEVEL và trong một Detected Field, và Inspector tô đúng chỗ
- [x] 5.5 Test ⌘C: text đang bôi thắng Line Selection; ⌘-click hai dòng chỉ chép hai dòng đó
- [x] 5.6 Sửa các test đang dùng "Show only rows where…" / "Highlight rows where…" (`filter_highlights.rs`, `focus_pane.rs`) sang tạo điều kiện từ right dock (không test nào dùng các mục này; chỉ sửa `bookmarks.rs` cho menu con)
- [x] 5.7 Chạy các test của `log_nsh` liên quan (bookmarks, focus_pane, filter_highlights, marker), không chạy cả bộ

## 6. Tài liệu

- [x] 6.1 Sửa `CONTEXT.md`: Selection Menu (bỏ "on a cell, Show only / Hide its value and Highlight rows where …"), Line Menu (mở cả khi chưa chọn, menu con), Line Selection, Marker (bôi được ở mọi ô)
- [x] 6.2 Chạy `openspec validate line-and-text-menus`
