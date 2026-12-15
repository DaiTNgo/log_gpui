## Why

Tab Bookmarks có ba đường lấy dữ liệu ra: icon Copy (dòng thô), "Copy as Markdown" và "Export…". Sau `bookmark-export-report`, Export đã ra đủ ghi chú, log và ảnh, nên "Copy as Markdown" chỉ là một nửa của Export (cùng Markdown, thiếu ảnh) và icon Copy lấy dòng không kèm ghi chú. Người dùng muốn một lối ra duy nhất, ngắn gọn.

## What Changes

- Bỏ nút Copy và menu ⋯ ("Copy as Markdown", "Export…") của khung nhóm Bookmarks; thay bằng một nút Export bấm là mở hộp thoại lưu.
- Bỏ `copy_bookmarked`, `copy_markdown`, `bookmarks_markdown` và `bookmarks_menu`; Markdown chỉ còn đi qua Export.
- Nút Export luôn có mặt, mờ và không làm gì khi danh sách rỗng (khung không đổi chỗ).
- **BREAKING** (nhỏ): hết cách chép Bookmark vào clipboard từ tab này; muốn chép dòng thì chọn dòng ở Gutter rồi copy như thường.

## Capabilities

### New Capabilities

### Modified Capabilities
- `bookmark-list`: khung nhóm Bookmarks có đúng một nút Export thay cho nút Copy và menu ⋯.
- `bookmark`: Bookmarks Tab chỉ có nút Export; bỏ các chỗ nhắc Copy và "Copy as Markdown".
- `bookmark-export-report`: Markdown chỉ đi qua Export; nút (không còn menu) mở hộp thoại.

## Impact

- Code: `crates/log_nsh/src/bottom/view.rs` (nút), `crates/log_nsh/src/marks.rs` (bỏ bốn hàm).
- Test: `bookmark_lists.rs`, `live_bookmarks.rs`, `bottom_no_shift.rs`.
- Không thêm dependency.
