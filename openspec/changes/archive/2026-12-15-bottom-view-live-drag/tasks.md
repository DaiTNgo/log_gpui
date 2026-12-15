## 1. Thứ tự chung và phép biến đổi bố cục (`bottom/layout.rs` & `bottom/mod.rs`)

- [x] 1.1 Cập nhật `fix_open`, `hide` và `sides` trong `crates/log_nsh/src/bottom/mod.rs` để duyệt các nhóm theo `Layout.order` thay vì hằng `KINDS` cố định
- [x] 1.2 Bổ sung các hàm biến đổi thuần trên `Layout` trong `crates/log_nsh/src/bottom/layout.rs`: đổi chỗ/chèn nhóm trong `order` trên hàng tab, tách nhóm sang `Left`/`Right`, gộp về `Place::Tab` tại vị trí chỉ định, và đảo vế cột bên khi kéo nhóm duy nhất đang ở `Place::Tab` (bất biến neo cột `Tab`)
- [x] 1.3 Viết unit test trong `bottom/layout.rs` cho việc đổi thứ tự trên hàng tab, tách/gộp, bất biến neo cột `Tab` và đọc/ghi `bottom_view.tsv`

## 2. Máy trạng thái nắm kéo và Live Relayout (`bottom/dnd.rs` & `bottom/mod.rs`)

- [x] 2.1 Mở rộng trạng thái kéo trong `Bottom` (`mod.rs`): thêm `group_refs: [ElementRef; 4]`, `group_at: Signal<[Option<Rect>; 4]>`, bộ đếm thế hệ đo `meas_gen`, cờ `dragged` nuốt `on_press` sau khi kéo, và trạng thái `Idle / Pending / Dragging` kèm snapshot `(Layout, FpTab)` ban đầu
- [x] 2.2 Cài đặt bộ kích hoạt kép trên khung nhóm trong `dnd.rs`: timer long-press `~200ms` theo token và ngưỡng `DRAG_SLOP = 8.0` pt (bỏ qua khi đang `renaming` danh sách Bookmarks), cùng phím `Escape` / `TouchPhase::Cancel` để khôi phục snapshot ban đầu
- [x] 2.3 Cài đặt bộ giải vùng kéo Hướng A+ trong `dnd.rs` chạy trực tiếp ở `TouchPhase::Move` có khóa thế hệ `meas_gen` và vùng đệm hysteresis `~40pt`: đổi chỗ trong Đường ray Tab, bứt mép Trái/Phải và vùng thân kèm `share_widths`, đổi chỗ cột bên, và gộp về hàng tab
- [x] 2.4 Cập nhật effect lưu cấu hình trong `bottom/mod.rs` để hoãn ghi `bottom_view.tsv` khi đang ở trạng thái `Dragging` (chỉ ghi một lần khi nhả chuột), tương tự khi đang kéo splitter

## 3. Giao diện khung nhóm đồng nhất và phản hồi thị giác (`bottom/view.rs` & `lib.rs`)

- [x] 3.1 Cập nhật `tab_row` trong `crates/log_nsh/src/bottom/view.rs` để vẽ các `group_box` và các chip `own window` theo thứ tự `Layout.order`, gắn `group_refs[idx(k)]` cho từng khung nhóm
- [x] 3.2 Gắn sự kiện chạm nắm kéo lên phần tab của `group_box` (không bọc lên vùng nút `actions` và nút đóng `×`), nuốt `on_press` của tab khi `dragged` bật, và vẽ viền `pal::ACCENT` (kèm `test_id` `bv-dragging-<id>`) khi nhóm đó đang ở trạng thái `Dragging`
- [x] 3.3 Bỏ `grip` (`⋮⋮`) khỏi `split_bar` trong `view.rs`; xóa lớp phủ tĩnh `drop_hint` khỏi `dnd.rs`, `bottom/mod.rs` và `crates/log_nsh/src/lib.rs`, gộp con trỏ `Cursor::Grabbing` toàn cửa sổ khi đang kéo nhóm vào `grab_cursor`

## 4. Kiểm thử

- [x] 4.1 Cập nhật `crates/log_nsh/tests/bottom_view.rs` (bỏ các tham chiếu cũ tới `id:*-grip` và `id:panel-drop*`) và bổ sung kịch bản kiểm thử headless cho: bấm nhanh vẫn chuyển tab, nhấn giữ / kéo đổi thứ tự khung ngay trên hàng tab, kéo tách sang Left/Right với live relayout trước khi thả chuột, kéo gộp về hàng tab, kéo đổi chỗ cột neo Tab duy nhất với cột bên, và nhấn `Esc` hoàn tác
- [x] 4.2 Chạy kiểm thử liên quan (`cargo test -p log_nsh --lib bottom` và `cargo test -p log_nsh --test bottom_view --test bottom_no_shift --test bottom_view_shown`) để xác nhận toàn bộ kịch bản xanh và không gây xô lệch hàng tab
