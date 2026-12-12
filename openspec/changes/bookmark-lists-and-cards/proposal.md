## Why

Một Log Space có thể có nhiều danh sách Bookmarks, nhưng danh sách chỉ có tên đánh số ("Bookmarks 2"), Bookmark không chuyển được giữa các danh sách, và chưa rõ đóng một danh sách thì Bookmark của nó đi đâu. Thẻ Bookmark cũng chưa cho biết đoạn nó giữ kéo dài bao lâu, và ở Live Log Space một dòng đã đánh dấu lặng lẽ biến mất khi rời Live Window.

## What Changes

- **Đổi tên danh sách Bookmarks**: double click tên tab, hoặc "Rename…" trong menu chuột phải.
- **Chuyển Bookmark sang danh sách khác**: chuột phải thẻ → "Move to ▸".
- **Đóng danh sách còn Bookmark**: các Bookmark chuyển sang danh sách đầu tiên còn lại, không bị xoá.
- **Δt của thẻ** ở dòng phụ, từ dòng sớm nhất tới dòng muộn nhất.
- **Click một dòng trong thẻ là tới dòng đó**; bỏ nút "Go to this line in the view" (spec `bookmark` đã quy định vậy, code chưa theo).
- **Dòng đã rời Live Window ở lại trong thẻ** dưới dạng "no longer held", thay vì rời khỏi Bookmark. **BREAKING**: spec hiện quy định dòng đó rời Bookmark và Bookmark hết dòng thì biến mất.
- **Bỏ "Open in new tab"** của Bookmarks; nút ⋯ còn "Copy as Markdown" và "Export lines…". **BREAKING**
- Dòng trong thẻ tiếp tục là nguyên văn dòng lưu, không theo bộ cột đang bật.

**Ngoài phạm vi:**
- Chỗ đặt của Bookmarks (Left / Right / cửa sổ riêng): `bottom-view-placement`.
- Menu con "Add to Bookmark" của Line Menu: đã làm ở `line-and-text-menus`.
- Giữ Bookmark của Live Log Space qua lần khởi động.

## Capabilities

### New Capabilities

- `bookmark-list`: tên, đóng và nội dung menu của một danh sách Bookmarks; chuyển Bookmark giữa các danh sách; Δt của thẻ.

### Modified Capabilities

- `bookmark`: requirement "Bookmark giữ dòng, không giữ bản sao" đổi cách xử lý dòng rời Live Window.

## Impact

- `crates/log_nsh/src/marks.rs`: `Bookmark.list`, tên danh sách, chuyển danh sách, dòng không còn được giữ.
- `crates/log_nsh/src/bookmarks.rs`: thẻ (Δt, click dòng, bỏ nút →, dòng "no longer held", menu chuột phải).
- `crates/log_nsh/src/bottom.rs`: tên tab danh sách, `list_menu` (Rename…, Close list), `close_list`, menu ⋯.
- `crates/log_nsh/src/kept_bookmarks.rs` và `bottom_tabs.tsv`: lưu tên danh sách.
- `crates/log_nsh/src/time_delta.rs`: dùng lại hàm định dạng khoảng thời gian.
- `crates/log_nsh/tests/bookmarks.rs`, `live.rs`.
- `CONTEXT.md`: Bookmark, Bookmarks Tab.
