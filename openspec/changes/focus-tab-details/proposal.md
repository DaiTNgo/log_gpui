## Why

Sau change `shared-search-focus-group`, mọi Focus Tab nhận cùng một Search và chỉ khác nhau ở Find và Find Filter. Hàng tab và thanh Find hiện không cho biết tab nào đang bị thu hẹp, còn bao nhiêu dòng, hay vì sao tab trống; thanh Find mang một công tắc không thuộc về Find; và tab có hai lối đưa dòng ra ngoài làm cùng một việc.

## What Changes

- **Dấu phễu trên tên tab** đang bật Find Filter.
- **⌘F đưa con trỏ vào ô Focus Find** khi con trỏ đang ở Bottom View; ở chỗ khác ⌘F vẫn là "Search: Find in Log".
- **Bỏ bút Search Highlight khỏi thanh Find.** Công tắc đó chỉ còn ở Settings › Log view. **BREAKING**
- **Số dòng ở thanh Find theo ba trạng thái**: "1 204 lines", "3 of 41", "41 of 1 204 lines".
- **Focus Tab của Live Log Space bám dòng mới nhất** khi người dùng đang ở cuối danh sách, và đứng yên khi đã cuộn lên.
- **Ba câu trạng thái rỗng** khác nhau, câu thứ ba kèm nút tắt Find Filter.
- **Bỏ "Open in new tab" và nút ⋯** của Focus Tab; "Export lines…" chuyển vào menu chuột phải của tab. **BREAKING**
- Focus Tab đóng bằng nút × (khi có từ hai tab) và menu chuột phải; không gán phím đóng.

**Ngoài phạm vi:**
- Một Search cho cả nhóm, cách đánh số tab: `shared-search-focus-group`.
- Icon history của ô Find: `search-and-find-history`.
- Icon chỗ đặt, mặc định ẩn: `bottom-view-placement`.

## Capabilities

### New Capabilities

- `focus-tab`: hàng tab, thanh Find, số dòng, cách bám dòng mới, trạng thái rỗng và các hành động trên cả tab của một Focus Tab.

### Modified Capabilities

(không có)

## Impact

- `crates/log_nsh/src/focus_pane.rs`: thanh Find (bỏ bút, số dòng), trạng thái rỗng, `more_menu` (xoá), bám dòng mới.
- `crates/log_nsh/src/bottom.rs`: tên tab (dấu phễu, nút ×), menu chuột phải của tab (thêm Export lines…), bỏ nút ⋯ cho Focus.
- `crates/log_core/src/keymap.rs`, `palette_ui.rs`: lệnh "Focus Find: Focus the Find Field", ⌘F theo ngữ cảnh.
- `Ws::open_lines_in_tab`: xoá nếu không còn nơi gọi (xem `bookmark-lists-and-cards`).
- `crates/log_nsh/tests/focus_pane.rs`, `bottom_view.rs`.
- `CONTEXT.md`: Focus Tab, Focus Find, Search Highlight.
- Làm sau `shared-search-focus-group`, `bottom-view-placement`, `search-and-find-history` (cùng thanh Find và header).
