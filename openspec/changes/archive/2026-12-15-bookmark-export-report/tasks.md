## 1. Spike: vẽ ảnh ngoài màn hình

- [x] 1.1 (làm bằng example tạm đã bỏ sau khi chạy) Viết một đoạn thử nhỏ gọi `Painter::render` với `fill_text` bằng font mono của app, tiếng Việt có dấu và một đoạn tô màu, ở `scale = 2.0`, rồi ghi PNG ra đĩa
- [x] 1.2 (macOS: 1 ảnh, 122 KB, 78 ms; Windows Cloud PC do người dùng xác nhận ổn khi archive) Chạy đoạn thử trên macOS và trên Windows Cloud PC không GPU (WARP); ghi kết quả (thành công, thời gian, kích thước file) vào `design.md`. Nếu Windows lỗi, dừng và cân lại phần ảnh trước khi làm tiếp

## 2. Markdown mới

- [x] 2.1 Đổi `bookmarks_markdown_in` ([marks.rs](crates/log_nsh/src/marks.rs)) theo spec: tiêu đề bước gồm số thứ tự, file, khoảng dòng, giờ, Δt; ghi chú trong khối trích dẫn "Why these lines matter" giữ xuống dòng; code block chứa số dòng và text đủ; dòng không còn giữ bị bỏ; Bookmark không còn dòng nào vẫn có tiêu đề và ghi chú
- [x] 2.2 Dùng lại `card_time` và `Ws::bookmark_span` cho Δt trong Markdown (đưa hàm giờ và Δt về chỗ cả `bookmarks.rs` lẫn `marks.rs` gọi được, kể cả khi chạy trong `write_off_ui` không có `Ws`)
- [x] 2.3 Thêm tham số "có liên kết ảnh": Export chèn `![](<tên>-N.png)` ở đầu, "Copy as Markdown" không chèn
- [x] 2.4 Test Markdown: ghi chú ở khối riêng, dòng 600 ký tự không bị cắt, dòng không còn được giữ, Bookmark chỉ còn dòng không giữ, Copy không có liên kết ảnh (mở rộng `kept_bookmarks_notes.rs` hoặc `bookmark_lists.rs`)

## 3. Hộp thoại và tên file

- [x] 3.1 Đổi `export_bookmarks` ([marks.rs](crates/log_nsh/src/marks.rs)): tên gốc mặc định `<space>-bookmarks` không đuôi; bỏ đuôi `.md` hay `.png` người dùng gõ; ghi `<tên>.md` trước rồi `<tên>-N.png`
- [x] 3.2 Đổi nhãn menu thành "Export…" ở `bookmarks_menu`; không có Bookmark nào thì không ghi file và status bar nói không có gì để xuất
- [x] 3.3 Giữ `write_off_ui` cho Markdown; bytes ảnh nhận từ `Painter::render` cũng ghi qua `write_off_ui`; cập nhật `probe::take_exports` nếu cần để test thấy cả hai file
- [x] 3.4 Cập nhật `crates/log_nsh/tests/exports.rs`: Export Bookmarks ghi `.md` và `-1.png`, đuôi người dùng gõ bị bỏ, ghi ngoài UI thread

## 4. Tách dữ liệu bố cục khỏi View

- [x] 4.1 Tách hàm tạo danh sách hàng của thẻ (`Part::Line`, `Part::Gap`, dòng không còn giữ, đầu thẻ) trong [bookmarks.rs](crates/log_nsh/src/bookmarks.rs) khỏi việc dựng `View`, để UI và bộ vẽ ảnh cùng dùng
- [x] 4.2 Đưa các hằng số kích thước của thẻ (`LINE_NO_W`, `CARD_ONE_ROW_W`, `BTN_XS`, `font::*`, `sp::*`) về chỗ cả hai bên dùng được; không đổi giá trị
- [x] 4.3 Chạy các test bookmark có sẵn (`cargo test --test bookmark_lists`, `kept_bookmarks`, `kept_bookmarks_notes`) để chắc UI không đổi

## 5. Bộ vẽ ảnh bằng Painter

- [x] 5.1 Tạo module mới (ví dụ `bookmarks_image.rs`) nhận danh sách Bookmark, `SharedSpace` và bề rộng, trả về danh sách ảnh theo từng khối thẻ
- [x] 5.2 Vẽ đầu thẻ: số thứ tự, ghi chú, file và khoảng dòng, giờ và Δt, tên agent nếu có; đầu thẻ hai hàng khi hẹp hơn `CARD_ONE_ROW_W`
- [x] 5.3 Vẽ các dòng: số dòng, text cắt "…" ở bề rộng ảnh (`measure_text`), màu từ `paint_of`; hàng "⋯" khi đóng; hàng "no longer held" mờ
- [x] 5.4 Không vẽ nút ×, "+ Add lines", "↑ More above", "↓ More below", viền Target Bookmark hay hover
- [x] 5.5 Tách ảnh: gom thẻ cho tới khi vượt 8.192 pt, thẻ quá cao tách ở ranh giới dòng và lặp đầu thẻ ở ảnh sau; đặt tên `-1.png`, `-2.png`...
- [x] 5.6 Gọi `Painter::render` với `scale = 2.0` cho từng ảnh; chờ kết quả bất đồng bộ; xử lý lỗi `TooLarge`, timeout và nền tảng không hỗ trợ
- [x] 5.7 Nối vào `export_bookmarks`: Markdown ghi trước; ảnh lỗi thì Markdown ở lại không có liên kết ảnh và status bar báo lý do

## 6. Test ảnh khớp UI

- [x] 6.1 Test dữ liệu của ảnh: `rows()` cho đúng đầu thẻ, hàng "no longer held", "⋯", số dòng thật và màu Marker như `items()` của tab, và bố cục (`pictures`) vẽ đúng chữ, "…" và Marker. (Headless engine không vẽ ảnh được nên không so pixel; so bằng mắt ở 6.4)
- [x] 6.2 Test tách ảnh: danh sách giả cao hơn 8.192 pt cho ra nhiều ảnh, không thẻ bị cắt giữa chừng, thẻ 500 dòng tách và lặp đầu thẻ
- [x] 6.3 Test lỗi ảnh: giả lỗi `Painter::render` thì file `.md` vẫn ghi và không có liên kết ảnh
- [x] 6.4 (người dùng xác nhận ổn khi archive) Kiểm tra bằng mắt: Export một Log Space thật có Marker và highlight, mở `.png` và `.md` cạnh Bookmarks Tab trên UI, so từng thẻ

## 7. Spec và tài liệu

- [x] 7.1 Cập nhật `openspec/specs/bookmark/spec.md` và thêm `bookmark-export-report` khi archive change
- [ ] 7.2 Ghi một ADR ngắn trong `docs/adr/` về quyết định "ảnh vẽ lại bằng Painter, không chụp; Markdown giữ text đủ" nếu design được giữ nguyên sau spike
