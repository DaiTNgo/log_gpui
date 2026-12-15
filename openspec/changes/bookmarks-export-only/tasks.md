## 1. Nút Export

- [x] 1.1 `bottom/view.rs`: thay `bm-copy` và `bm-more` bằng một nút `bm-export` (icon khay + mũi tên, tooltip "Export…"), mờ và không làm gì khi danh sách rỗng, bấm gọi `export_bookmarks`
- [x] 1.2 `marks.rs`: bỏ `copy_bookmarked`, `copy_markdown`, `bookmarks_markdown`, `bookmarks_menu` và import thừa; sửa chú thích còn nhắc clipboard

## 2. Test

- [x] 2.1 `bottom_no_shift.rs`: khung có `bm-export` (không còn `bm-copy`, `bm-more`) và vẫn không đổi chỗ khi danh sách rỗng rồi có Bookmark
- [x] 2.2 `bookmark_lists.rs`: bấm `bm-export` (không menu) ghi `.md`; không có "Copy as Markdown"
- [x] 2.3 `live_bookmarks.rs`: thay phần Copy as Markdown / Copy bằng Export: file Markdown có ghi chú và dòng 4, không có dòng 2
- [x] 2.4 Chạy các test liên quan: unit `marks::`/`bookmarks`, `exports`, `bookmark_lists`, `live_bookmarks`, `bottom_no_shift`, `bottom_view`

## 3. Spec

- [ ] 3.1 Archive để sync `bookmark`, `bookmark-list`, `bookmark-export-report`
