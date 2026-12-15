## MODIFIED Requirements

### Requirement: Hành động trên cả danh sách
Khung của nhóm Bookmarks trong hàng tab SHALL có nút + tạo danh sách mới và đúng một nút Export (tooltip "Export…") cho danh sách đang mở; nút Export SHALL luôn có mặt, mờ và không làm gì khi danh sách chưa có Bookmark, để khung không đổi chỗ khi danh sách đầy lên hay rỗng đi. Bấm Export SHALL mở ngay hộp thoại lưu của Export; khung SHALL NOT có nút Copy hay nút ⋯ với menu. Danh sách Bookmarks SHALL NOT có "Open in new tab". Menu chuột phải của tab danh sách SHALL có "Rename…", "Close list" và các mục chỗ đặt.

#### Scenario: Chỉ một nút Export
- **WHEN** danh sách đang mở có Bookmark
- **THEN** khung nhóm Bookmarks có nút + và nút Export, không có nút Copy và không có nút ⋯; bấm Export mở hộp thoại lưu
