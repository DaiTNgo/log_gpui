## 0. Trước khi bắt đầu

- [x] 0.1 Archive change `bottom-view-drop-preview`

## 1. Mô hình `Layout` theo cột

- [x] 1.1 `Slot { Col(u8), Window }`, `Layout { slot, order, open: [FpTab; 4], widths, bottom_h, left_w, right_w }` vẫn `Copy + PartialEq`; `Default` là một cột chứa mọi nhóm
- [x] 1.2 Phép thuần: `columns()`, `column_of(k)`, `join(k, col, before)`, `split(k, col, side)`, `to_window(k)`, `back(k)`, `normalized()` (dồn các cột rỗng, sửa `open` của mỗi cột), `shared(total, present)`
- [x] 1.3 Bỏ `Place`, `moved`, `beside`, `detach_to_side`, `merge_to_tab`, `flip_side_for_anchor`, `on`
- [x] 1.4 Unit test: split, join, cột rỗng biến mất, split khi đứng một mình không đổi gì, back từ Window, `open` của cột sau khi nhóm rời đi

## 2. `bottom_view.tsv`

- [x] 2.1 Ghi format mới (`col.<k>`, `order`, `open.<i>`, `width.<i>`, các kích thước)
- [x] 2.2 Đọc format mới; đọc format cũ (`place.*`, `split`, `float`, `split_w*`) thành cột theo quy tắc Left → Tab → Right
- [x] 2.3 Unit test: đọc lại đúng cái đã ghi, đọc các file cũ (gồm file có `split` và `float`), dòng hỏng giữ mặc định

## 3. Trạng thái và API của Bottom View

- [x] 3.1 `mod.rs`: `arrangement` = `(slot, order)`; `column_of`, `in_sight`, `active` (cột đang làm việc), `open_on`, `focus_part`, `fix_open` cho từng cột, `hide`, `toggle_part`
- [x] 3.2 `move_to` thay bằng `split_to(k, side)`, `join_to(k, col)`, `to_window(k)`, `back(k)`; chia lại độ rộng khi có cột mới
- [x] 3.3 Sửa những chỗ gọi từ ngoài: `palette_ui.rs`, `inspector.rs`, `history.rs`, `focus_pane.rs` (`place == Place::Tab`, `place_items`)

## 4. View theo cột

- [x] 4.1 `column(w, i)`: hàng tab của cột (các group box, icon chỗ đặt trên nhóm đang mở, chip Window ở cột 0) và phần thân của nhóm đang mở
- [x] 4.2 Một cột: vẽ phẳng; từ hai cột: island + `GAP`; splitter ở mép phải mỗi cột trừ cột cuối; cột cuối lấp phần còn lại; `min_width` của cột là mức lớn nhất của các nhóm trong nó
- [x] 4.3 Bỏ `tab_row` / `split_bar` / `side_part` cũ; giữ `rail_dx` trên group box và `drop_zone` ngoài `dynamic()`
- [x] 4.4 `measure_view` đo `cols`, `bars`, `groups` theo `meas_gen`

## 5. Thả theo cột

- [x] 5.1 `DropGeom { shown, cols, bars, groups, layout, present }`, `DropPlan { layout, kind, open, focus, share, zone, insert_x, slot }`, `DropKind { Reorder, Join, SplitLeft, SplitRight }`
- [x] 5.2 `decide` với ba loại kết quả (bảng trong design.md), trả `None` khi layout không đổi
- [x] 5.3 Lớp phủ: nhãn theo `kind` ("Join tabs", "Split left", "Split right"), vạch chèn 2pt tại `insert_x` trên thanh tab khi `Join`
- [x] 5.4 Unit test `decide`: reorder trong cột, join cột khác ở đúng chỗ chèn, split trái/phải ở cột đầu/giữa/cuối, đứng một mình thả vào mép giáp cột mình thì `None`, giữa thân thì `None`, ngoài Bottom View thì `None`

## 6. Menu và lệnh

- [x] 6.1 `place_items`: Split Left, Split Right (mờ khi đứng một mình), Move to ▸ (mỗi cột khác, tên các nhóm), Open in new window
- [x] 6.2 Lệnh: giữ id `bottom_view.{inspector,terminal}_{left,split,tab,window}`, đổi tên thành Split Left / Split Right / Move to the First Column / Move to a New Window
- [x] 6.3 Chip Window ở cuối hàng tab cột 0, bấm thì về cuối cột 0

## 7. Test giao diện

- [x] 7.1 Viết lại phần chỗ đặt trong `tests/bottom_view.rs`: Split Right, Move to ▸, cột rỗng biến mất, Window và chip, giữ lại qua restart, Reset
- [x] 7.2 Kéo thả: reorder trong cột (trượt, chưa đổi trước khi thả), join cột khác (lớp phủ "Join tabs", kết quả đúng chỗ), split ở mép (lớp phủ "Split right", độ rộng chia đều), giữa thân không đổi, Esc
- [x] 7.3 Đọc một `bottom_view.tsv` cũ trong config của test và kiểm tra các cột
- [x] 7.4 Chạy `cargo test --test bottom_view` và unit test `bottom::` (chỉ những test này)
- [ ] 7.5 Chạy thử trên Cloud PC (WARP): kéo qua lại, xem các khung trượt và lớp phủ có giật không (task 1.2 còn mở của `bottom-view-drop-preview`)

## 8. Tài liệu

- [x] 8.1 `CONTEXT.md`: viết lại đoạn Bottom View, và các câu "Tab / Left / Right / own window" ở Terminal và Inspector
- [x] 8.2 Doc comment đầu `bottom/mod.rs`, `bottom/layout.rs`, `bottom/dnd.rs`
- [x] 8.3 Cập nhật ticket `.scratch/bottom-view-dnd-ux/issues/02-…` và `03-…` khi xong

> Sau khi archive change này: áp delta `bottom-view-layout` còn chờ của `archive/2026-12-17-otel-viewer-tab` (requirement "Cột của Bottom View" có thêm nhóm OpenTelemetry, một đến năm cột). Xem cuối `tasks.md` của change đó.
