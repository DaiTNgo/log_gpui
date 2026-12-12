## 1. Tên danh sách

- [ ] 1.1 Thêm tên tuỳ chọn cho mỗi danh sách Bookmarks; tên mặc định "Bookmarks" / "Bookmarks N"
- [ ] 1.2 Sửa tên tại chỗ: double click tên tab và "Rename…" trong `list_menu`; Enter, Esc, tên rỗng, tối đa 40 ký tự
- [ ] 1.3 Lưu và đọc lại tên cùng danh sách

## 2. Chuyển và đóng

- [ ] 2.1 Menu chuột phải của thẻ: "Move to ▸" (các danh sách khác) và "Remove bookmark"; không có "Move to" khi một danh sách
- [ ] 2.2 Chuyển Bookmark xuống cuối danh sách đích, có Undo
- [ ] 2.3 `close_list`: danh sách còn Bookmark thì chuyển chúng sang danh sách đầu tiên còn lại, báo ở status bar, có Undo mở lại danh sách

## 3. Thẻ

- [ ] 3.1 Δt ở dòng phụ, dùng hàm định dạng của `time_delta`; chỉ khi có từ hai dòng có timestamp
- [ ] 3.2 Bấm một dòng của thẻ gọi `show_line`; bỏ nút "Go to this line in the view"; kéo bôi text không tính là bấm
- [ ] 3.3 Kiểm tra dòng trong thẻ không đọc `Cols`

## 4. Dòng không còn được giữ

- [ ] 4.1 Trong `marks.rs`, giữ vị trí của dòng đã rời Live Window thay vì bỏ khỏi `rows`; phân biệt với dòng của file bị bỏ
- [ ] 4.2 Vẽ hàng mờ "no longer held" trong thẻ; không bấm được; vẫn có nút bỏ dòng
- [ ] 4.3 Copy, Copy as Markdown, Export bỏ qua các dòng đó; Gutter không vẽ vạch cho chúng
- [ ] 4.4 Bookmark không còn dòng nào được giữ vẫn ở lại

## 5. Hành động trên danh sách

- [ ] 5.1 Bỏ "Open in new tab" khỏi menu ⋯ của Bookmarks; xoá `open_lines_in_tab` nếu không còn nơi gọi
- [ ] 5.2 `list_menu`: Rename…, Close list, các mục chỗ đặt

## 6. Test

- [ ] 6.1 Test đổi tên, huỷ, tên rỗng, giữ qua lần mở lại
- [ ] 6.2 Test Move to và Undo; không có "Move to" khi một danh sách
- [ ] 6.3 Test Close list rỗng, còn Bookmark, Undo, danh sách cuối cùng
- [ ] 6.4 Test Δt của thẻ: nhiều dòng, một dòng
- [ ] 6.5 Test bấm dòng trong thẻ tới dòng đó; không còn nút →
- [ ] 6.6 Test Live: dòng rời Live Window thành "no longer held", các lệnh chép bỏ qua, thẻ không biến mất; bỏ file thì Bookmark vẫn biến mất
- [ ] 6.7 Test menu ⋯ có đúng hai mục
- [ ] 6.8 Chạy `bookmarks` và `live` của `log_nsh`, không chạy cả bộ

## 7. Tài liệu

- [ ] 7.1 Sửa `CONTEXT.md`: Bookmark, Bookmarks Tab
- [ ] 7.2 Chạy `openspec validate bookmark-lists-and-cards`
