## 1. Spike: dịch group box không cần transform

- [x] 1.1 Trong một nhánh thử, cho một group box trên hàng tab `.relative().left(move || px(dx))` theo một signal. Kiểm tra: các khung bên cạnh không nhảy layout, `place_btn` không bị dựng lại (cú kéo đang chạy không bị ngắt khi `dx` đổi)
- [ ] 1.2 Chạy thử trên Cloud PC (WARP), dịch qua lại liên tục trong lúc kéo, xem có giật không. Ghi kết quả và cách đã chọn (inset `left` / margin / khung giả) vào design.md

## 2. Tách solver: `decide` + `apply`

- [x] 2.1 Thêm `DropGeom` (chụp `shown_at`, `center_at`, `part_at`, `group_at`, `layout`, các nhóm có mặt) và `DropPlan` (các nhánh `Reorder`, `Detach`, `MergeToTab`, `MergeSideIntoTab`, `MergeBoth`, `SwapSides`, `FlipForAnchor`, mỗi plan kèm `zone`) trong `bottom/dnd.rs`
- [x] 2.2 Viết `decide(k, x, y, &DropGeom) -> Option<DropPlan>` thuần, chuyển từng nhánh của `apply_drop_layout` sang. Thêm dải mép `EDGE` cho nhóm Tab trong thân: phần giữa trả `None`
- [x] 2.3 Viết `apply(w, DropPlan)` gọi lại `layout.*`, `tab.set`, `focus_part`, `share_widths` / `schedule_measure` như hiện tại. Bỏ `apply_drop_layout`
- [x] 2.4 Unit test cho `decide`: đổi thứ tự trên hàng tab, tách Left/Right ở dải mép, giữa thân trả `None`, gộp cột bên về hàng tab, đổi chỗ hai cột bên, lật cột quanh nhóm Tab duy nhất, thả ngoài Bottom View trả `None`

## 3. State báo trước

- [x] 3.1 Thêm vào state Bottom View (`bottom/mod.rs`) `plan: Signal<Option<DropPlan>>` và `rail_dx: Signal<[f32; 4]>`
- [x] 3.2 Hàm tính `rail_dx` từ `DropPlan::Reorder` và `group_at` (nhóm đang kéo nhảy tới chỗ đích, các nhóm bị vượt qua dịch ngược lại một khoảng bằng độ rộng nhóm kéo cộng `sp::MD`), kèm unit test
- [x] 3.3 `on_drag_over` trên Bottom View: chụp geom, `decide`, chỉ set `plan` và `rail_dx` khi khác giá trị cũ
- [x] 3.4 `on_drag_leave`: xoá `plan`, đặt `rail_dx` về 0, không đụng `layout`
- [x] 3.5 `on_drop`: tính lại `decide` từ vị trí thả, `apply` nếu có, rồi xoá `plan` và `rail_dx` trong cùng một lượt cập nhật. Gỡ mọi đường hoàn tác `layout` cũ của Esc nếu còn

## 4. Hiển thị

- [x] 4.1 Lớp phủ: view `absolute` là con trực tiếp của Bottom View, ngoài `dynamic()`, không nhận sự kiện con trỏ, vị trí là `zone − shown_at`, viền 2pt `pal::ACCENT`, nền accent alpha thấp, pill "Move here" ở giữa. Ẩn khi `plan` là `None` hoặc `Reorder`. Có `test_id` để test
- [x] 4.2 Group box trên hàng tab đọc `rail_dx[idx(k)]` chỉ trong closure style (theo cách đã chọn ở spike), không đọc trong thân `dynamic()`
- [x] 4.3 Xác nhận icon chỗ đặt mờ đi khi đang kéo (style `data-dragging`), nếu chưa có thì thêm

## 5. Test giao diện

- [x] 5.1 `tests/bottom_view.rs`: kéo qua dải mép phải thì lớp phủ hiện và `layout` chưa đổi; thả thì Inspector sang Right
- [x] 5.2 Kéo vào giữa thân thì không có lớp phủ; thả thì bố cục giữ nguyên
- [x] 5.3 Kéo dọc hàng tab qua tâm khung bên cạnh thì `rail_dx` khác 0 và `order` chưa đổi; thả thì `order` đổi và `rail_dx` về 0
- [x] 5.4 Kéo qua hàng tab → mép trái → giữa → mép phải rồi mới thả: cú kéo vẫn còn suốt quá trình, và kết quả khớp lớp phủ cuối
- [x] 5.5 Esc khi lớp phủ đang hiện: lớp phủ tắt, bố cục không đổi
- [x] 5.6 Chạy `cargo test --test bottom_view` (chỉ test này)

## 6. Tài liệu

- [x] 6.1 Cập nhật doc comment đầu `bottom/mod.rs` và `bottom/dnd.rs` cho đúng behavior mới (báo trước, vùng chết, chốt khi thả)
- [x] 6.2 Cập nhật `crates/log_nsh/README.md` nếu đoạn nói về kéo thả còn mô tả cách cũ
