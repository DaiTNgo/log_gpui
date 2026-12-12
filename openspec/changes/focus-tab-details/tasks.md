## 1. Hàng tab

- [ ] 1.1 Vẽ dấu phễu sau tên tab khi `find_filter` bật và Find khác rỗng; tooltip "Find Filter is on"
- [ ] 1.2 Nút × khi rê chuột, chỉ khi nhóm có từ hai Focus Tab
- [ ] 1.3 Menu chuột phải của tab: thêm "Export lines…" sau "Bookmark all lines"
- [ ] 1.4 Bỏ nút ⋯ và `more_menu` của Focus; xoá "Open in new tab"

## 2. Thanh Find

- [ ] 2.1 Xoá nút bút và `pen` khỏi thanh Find và khỏi `FTab` / `Fp`; Search Highlight chỉ đọc từ Setting
- [ ] 2.2 Chỗ ghi số theo ba trạng thái ("N lines", "n of N", "n of N lines"), số ít "1 line"
- [ ] 2.3 Thêm `Command` "Focus Find: Focus the Find Field" (`focus_pane.find`) vào Keymap và Command Palette
- [ ] 2.4 ⌘F theo ngữ cảnh: con trỏ ở Bottom View thì chạy `focus_pane.find`, ngoài ra `search.find`; đã ở ô Find thì chọn hết

## 3. Danh sách dòng

- [ ] 3.1 Ghi nhận "đang ở cuối" của mỗi Focus Tab; khi `listed` dài thêm thì cuộn tới cuối nếu đang ở cuối
- [ ] 3.2 Ba câu trạng thái rỗng và nút "Turn off Find Filter"

## 4. Test

- [ ] 4.1 Test dấu phễu: bật phễu có Find, bật phễu không Find, tab khác không có dấu
- [ ] 4.2 Test nút × chỉ có từ hai tab; ⌘W không đóng Focus Tab
- [ ] 4.3 Test ⌘F ở Bottom View và ở Main View
- [ ] 4.4 Test thanh Find không có bút; đổi Search Highlight ở Settings áp dụng cho Bottom View
- [ ] 4.5 Test số dòng ở ba trạng thái
- [ ] 4.6 Test bám dòng mới: ở cuối, đã cuộn lên, Main View không Follow
- [ ] 4.7 Test ba câu trạng thái rỗng và nút tắt phễu
- [ ] 4.8 Test menu của tab có "Export lines…", không có "Open in new tab", không có nút ⋯
- [ ] 4.9 Chạy `focus_pane`, `bottom_view` và `live` của `log_nsh`, không chạy cả bộ

## 5. Tài liệu

- [ ] 5.1 Sửa `CONTEXT.md`: Focus Tab, Focus Find, Search Highlight
- [ ] 5.2 Chạy `openspec validate focus-tab-details`
