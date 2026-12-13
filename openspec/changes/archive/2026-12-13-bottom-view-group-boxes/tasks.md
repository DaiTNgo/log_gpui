## 1. Status bar (đã làm, chỉ kiểm lại)

- [x] 1.1 `kit::bar_btn`: icon accent khi bật, không nền; dùng ở `status_bar.rs`, `devices/tab.rs`, `devices/files.rs`
- [x] 1.2 Footer của `right_dock.rs` và `devices/files.rs` bỏ nền `ACCENT_SOFT` khi bật
- [x] 1.3 Kiểm trên app: dock trái, Bottom View, footer right dock và dock Device chỉ đổi màu icon

## 2. Palette

- [x] 2.1 Thêm token `WELL` (nền quanh island) cho theme mặc định, tối hơn `DOCK` một bậc
- [x] 2.2 Map `WELL` từ `background` của theme Zed; bước nhẹ khi trùng `panel.background`

## 3. Island

- [x] 3.1 `bottom_view`: bọc trong lớp nền `WELL` đệm 6 px, island viền `LINE` bo 8 px, bỏ viền trên cũ
- [x] 3.2 Phần Left/Right là island anh em, khe 6 px, tay kéo resize trong khe

## 4. Hàng tab

- [x] 4.1 `tab_row`: mỗi nhóm một khung (viền `LINE`, góc vuông, không viền đáy), `gap(8)`, `items_end`
- [x] 4.2 `tab_of`: tab cao hết hàng, vạch dọc giữa tab; tab đang mở nền `BG`, che viền đáy; bỏ gạch accent và nền cả nhóm
- [x] 4.3 Lit chỉ đổi màu chữ (`FG` / `MUTED`); test id `…-lit` gắn vào chữ khi lit
- [x] 4.4 × chỉ khi rê chuột, cho mọi tab của nhóm có từ hai tab (Bookmarks theo cách của `focus_tab`)
- [x] 4.5 `group_tabs` và `split_bar` dùng cùng khung và tab

## 5. Hành động trong khung

- [x] 5.1 `actions(w, k)` thành con cuối của khung nhóm, không `flex_1`, không nền; bỏ dải `bv-actions`, id mới `bv-actions-<group>`
- [x] 5.2 Khung nhóm đang mở luôn hiện hành động; khung khác hiện khi rê chuột
- [x] 5.3 Focus: +, Copy, chỗ đặt; Bookmarks: +, Copy và ⋯ khi có Bookmark, chỗ đặt
- [x] 5.4 Terminal: ghi chú ngắn + chỗ đặt
- [x] 5.5 Inspector: `where_text` cắt ngắn được, `path_text` thành tooltip của nó; Pretty; chỗ đặt

## 6. Kiểm

- [x] 6.1 Sửa `tests/bottom_view.rs` theo id mới; thêm test: hành động nhóm khác hiện khi rê chuột, × chỉ khi rê chuột
- [x] 6.2 Chạy `tests/bottom_view.rs` và test của các phần đã đổi
- [x] 6.4 Bỏ island khi chưa tách; hành động chỉ ở nhóm đang mở, vạch dọc cao hết khung; × giữ chỗ (góp ý sau lần xem đầu)
- [x] 6.5 Góc vuông, vạch cao hết khung, hover nhẹ; × có nền riêng khi rê; mọi tab cùng độ đậm (không xô khi chuyển tab)
- [x] 6.3 Xem trên app thật (light), chốt khe 6 px (user, 2026-12-13); theme Zed tối chưa xem
