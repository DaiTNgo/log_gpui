## Why

Người dùng đã thử tay mô hình cột (change `bottom-view-columns`) và thấy hai chỗ chưa tiện:

- **Chỉ kéo được bằng icon chỗ đặt.** Icon nhỏ, trông như nút maximize, và chỉ hiện ở nhóm đang mở. Muốn kéo Bookmarks thì phải mở Bookmarks trước rồi mới tìm icon (ticket `.scratch/bottom-view-dnd-ux/issues/01-drag-by-tab.md`).
- **Nhấn giữ mà không thấy gì.** Preview của nsh chỉ hiện khi con trỏ đã đi được 4pt. Người dùng nhấn giữ trên tab thì không biết mình đã "cầm" được nhóm hay chưa.

Ngày 2026-12-17 người dùng chọn: kéo trên chính tab của nhóm, và long press thì hiện proxy ngay, không đợi di chuyển.

## What Changes

- **BREAKING:** mọi tab của một nhóm trên hàng tab đều là tay nắm kéo của cả nhóm đó: từng Focus Tab, từng danh sách Bookmarks, tab Terminal, tab Inspector. Kéo một Focus Tab là dời cả nhóm Focus. Sắp xếp lại từng Focus Tab không thuộc change này.
- Bấm nhanh trên tab vẫn mở tab đó. Chuột phải vẫn mở menu. Nhấp đúp vẫn đổi tên. Nút × trên tab và các nút hành động (`+`, Hide…) không kéo được.
- **Icon chỗ đặt không còn kéo được**, chỉ còn là nút mở menu chỗ đặt.
- **Long press trên một tab (khoảng 350ms) hiện proxy ngay tại con trỏ**: cùng nhãn tên nhóm với preview của nsh. Tab gốc mờ đi, và hai dải mép của mọi cột hiện mờ để báo có thể thả vào đâu (gộp luôn ticket 06). Khi con trỏ bắt đầu di chuyển, preview của nsh thay chỗ proxy ở đúng vị trí đó. Nhả chuột mà không di chuyển thì proxy và các dải mờ tắt, bố cục không đổi.
- Với chuột và trackpad, nhấn rồi di chuyển vẫn kéo ngay mà không cần giữ. nsh bắt đầu kéo khi con trỏ đi được 4pt và không có cách bắt buộc phải giữ trước; VS Code và Chrome cũng làm vậy với tab. Trên màn hình cảm ứng, nsh chỉ bắt đầu kéo sau long press.
- Trong lúc kéo (kể cả lúc proxy của long press đang hiện), con trỏ trên Bottom View có dạng bàn tay nắm (`Cursor::Grabbing`). Gộp luôn ticket 05.
- Các vùng thả, lớp phủ, nhãn và cách chốt khi thả giữ nguyên như trong `bottom-view-columns`.

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `bottom-view-layout`: sửa "Kéo thả một phần" (nguồn kéo là tab, long press hiện proxy và các dải mép, con trỏ bàn tay nắm) và "Icon và menu chỗ đặt" (icon chỉ mở menu).

## Impact

- `crates/log_nsh/src/bottom/view.rs`: `tab_row` gắn `drag_value` / `drag_preview` / `on_long_press` / `on_press_up` lên từng tab; `place_btn` bỏ `drag_value` và `drag_preview`. Thêm lớp vẽ proxy của long press và các dải mép mờ, ngoài `dynamic()`, cạnh `drop_zone`.
- `crates/log_nsh/src/bottom/mod.rs`: signal `lifted` (nhóm và điểm nhấn).
- `crates/log_nsh/src/bottom/dnd.rs`: bật/tắt `lifted`; `drag_over` tắt proxy của app khi preview của nsh đã chạy; cursor Grabbing.
- `crates/log_nsh/tests/bottom_view.rs`: kéo bằng tab; long press hiện proxy và dải mép; bấm nhanh vẫn mở tab; × không kéo.
- `openspec/specs/bottom-view-layout/spec.md`.
- Phụ thuộc: change `bottom-view-columns` phải được archive trước, vì change này sửa các requirement theo bản của nó.
