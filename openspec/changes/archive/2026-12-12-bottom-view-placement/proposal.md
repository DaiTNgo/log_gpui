## Why

Mỗi phần của Bottom View (Focus Tab, Bookmarks, Terminal, Inspector) đang có bốn chỗ đặt, trong đó "nổi" và "cửa sổ riêng" phục vụ cùng một nhu cầu, và hai nút riêng ("Split right", "Dock") cho cùng một việc là chọn chỗ đặt. Bottom View cũng chiếm nửa dưới màn hình ngay khi mở file, lúc nó chưa có gì để hiện. Change này rút gọn chỗ đặt, gom về một icon, và để Bottom View ẩn cho tới khi cần.

## What Changes

- **Bỏ chỗ đặt "nổi" (Float)** cho mọi phần của Bottom View, cùng thao tác kéo thả ra ngoài để nổi và các lệnh "Move … to Floating". **BREAKING**
- **Thêm chỗ đặt Left**: một phần có thể chiếm nửa trái hoặc nửa phải của Bottom View (hiện chỉ có nửa phải). "Split right" đổi tên thành **Right**.
- **Một icon chỗ đặt** (hình maximize) cho mỗi phần, thay hai nút "Split right" và "Dock". Bấm sổ menu: **Left**, **Right**, **Open in new window**, và **Back to tab** khi phần đó không ở tab. Icon không có hành động phóng to.
- **Bottom View mặc định ẩn** khi một Log Space được mở. **BREAKING**: trước đây trạng thái hiện/ẩn được nhớ cho cả app.
- **Tự mở một lần** cho mỗi lần mở Log Space, khi người dùng đặt Search khác rỗng hoặc thêm điều kiện Filter đầu tiên. Sau khi người dùng tự ẩn, nó không tự mở lại.
- ⌘J và nút ở status bar bật tắt Bottom View bất cứ lúc nào, kể cả khi chưa có Search hay Filter.
- **Bỏ nút ẩn (▾) ở cuối hàng tab** của Bottom View: status bar đã có nút bật tắt, không cần hai chỗ.
- Phần đang lưu ở chỗ "nổi" chuyển về tab; phần đang lưu "split" thành Right.

**Ngoài phạm vi:**
- Đưa một phần sang dock trái hay dock phải của cửa sổ.
- Hai phần split cùng lúc (một trái, một phải).
- Số lượng danh sách Bookmarks: vẫn có nhiều danh sách.
- Mô hình Search và Focus Tab: change `shared-search-focus-group`.

## Capabilities

### New Capabilities

- `bottom-view-layout`: các chỗ đặt của một phần của Bottom View, icon và menu chỗ đặt, và quy tắc hiện/ẩn Bottom View.

### Modified Capabilities

- `inspector`: requirement "Chỗ đặt Inspector" bỏ chỗ nổi, thêm Left, đổi cách chọn chỗ đặt.
- `bookmark`: requirement "Bookmarks Tab" đổi "một phần split bên phải" thành "một phần ở Left hoặc Right".

## Impact

- `crates/log_nsh/src/bottom.rs`: `Place` (bỏ `Float`, tách `Split` thành `Left` và `Right`), `Layout` và `bottom_view.tsv`, hàng tab, header của phần, kéo thả, danh sách lệnh "Move … to …", `focus_open`.
- `crates/log_nsh/src/focus_pane.rs`, `terminal.rs`, `inspector.rs`: bỏ nhánh vẽ khi nổi.
- `crates/log_nsh/src/search.rs`, `filter_hl.rs`: điểm báo Search / Filter đầu tiên để tự mở Bottom View.
- `crates/log_core/src/keymap.rs`: bỏ lệnh Floating, thêm lệnh Left.
- `crates/log_nsh/tests/bottom_view.rs`, `focus_pane.rs`.
- `CONTEXT.md`: Bottom View, Inspector, Focus Window.
