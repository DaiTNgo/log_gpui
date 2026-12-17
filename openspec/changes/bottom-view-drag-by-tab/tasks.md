## 0. Chuẩn bị

- [ ] 0.1 Archive change `bottom-view-columns` (để sau khi người dùng thử tay xong; code không phụ thuộc bước này, chỉ việc archive change này) (spec chính phải có bản theo cột của "Kéo thả một phần" và "Icon và menu chỗ đặt" trước khi change này được archive)

## 1. Tab là nguồn kéo

- [x] 1.1 `tab_row`: gắn `drag_value(DragValue::new(k))` và `drag_preview(drag_preview(k))` lên từng tab (Focus Tab, danh sách Bookmarks, Terminal, Inspector)
- [x] 1.2 Nút × trên tab mang `drag_value` riêng (`NoDrag`) mà `can_drop` của Bottom View từ chối, để kéo từ × không làm gì
- [x] 1.3 `place_btn`: bỏ `drag_value`, `drag_preview` và độ mờ khi kéo; giữ `on_press` mở menu; sửa tooltip `PLACE_DRAG_TIP` cho khớp
- [x] 1.4 Độ mờ của tab tính từ `lifted` và `dragged`, đọc trong closure `opacity`, không đọc trong `dynamic()` của hàng tab

## 2. Long press hiện proxy

- [x] 2.1 `Bottom`: thêm signal `lifted: Signal<Option<(FpTab, Point<Points>)>>`
- [x] 2.2 Tab: `long_press_delay(350.0)`, `on_long_press` đặt `lifted` theo điểm nhấn trừ gốc Bottom View (lấy từ lần đo `view` có sẵn), `on_press_up` xoá `lifted`
- [x] 2.3 `drag_over`, `drag_left`, `drop_group` cũng xoá `lifted`
- [x] 2.4 Lớp proxy ngoài `dynamic()`, cạnh `drop_zone`: `drag_preview(k)` đặt `absolute` tại điểm của `lifted`, `pointer_events(None)`, test id `bv-lift-proxy`

## 3. Dải mép mờ và con trỏ

- [x] 3.1 Trong lớp `drop_zone`: khi `lifted` hoặc `dragged` là `Some`, vẽ mỗi cột hai dải mép viền đứt màu `LINE`, rộng `edge_band(w)`, test id `bv-edge-{c}-{left|right}`; lớp phủ "Split…" vẽ đè lên
- [x] 3.2 Bottom View đặt `Cursor::Grabbing` theo signal khi `lifted` hoặc `dragged` là `Some`, không thêm view phủ lên trên

## 4. Test

- [x] 4.1 `bottom_view`: kéo tab "Focus 2" tới mép phải thì cả nhóm Focus sang cột mới
- [x] 4.2 Bấm nhanh trên tab vẫn mở tab, không có proxy hay lớp phủ
- [x] 4.3 Kéo từ nút × không làm gì, Focus Tab không bị đóng
- [x] 4.4 Kéo từ icon chỗ đặt không làm gì
- [x] 4.5 `drag_and_hold` với `hold` quá độ trễ long press: có `bv-lift-proxy` và các `bv-edge-*` trước khi di chuyển
- [x] 4.6 Long press rồi nhả tại chỗ: proxy và dải mép tắt, tab không mở, bố cục giữ nguyên
- [x] 4.7 Sửa các test kéo thả hiện có để kéo bằng tab thay vì `{id}-place`
- [ ] 4.8 Kéo trên tab của Live Log Space (Terminal có mặt) qua nhiều vùng: cú kéo không bị ngắt (chưa có test headless; `tests/terminal.rs` không kéo, cần kiểm tra khi thử tay)
- [x] 4.9 Chạy `cargo test --test bottom_view` và `cargo test --lib bottom::`

## 5. Tài liệu

- [x] 5.1 Cập nhật doc comment đầu `bottom/dnd.rs` và `bottom/view.rs` (nguồn kéo là tab, proxy của long press)
- [x] 5.2 Đánh dấu ticket 01, 05, 06 trong `.scratch/bottom-view-dnd-ux/issues/` là `resolved`, kèm tên change
- [ ] 5.3 Thử tay: proxy của long press nối liền với preview của nsh, 350ms có hợp không; thử trên Cloud PC (WARP)
