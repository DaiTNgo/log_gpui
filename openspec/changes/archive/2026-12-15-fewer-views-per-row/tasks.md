## 1. Kiểm tra trước và số đo gốc

- [x] 1.1 Kiểm tra trên macOS rằng một `Text` có `selectable(true)`, `selection_menu` và `on_text_selection_change` (không có view bọc) chọn được chữ, không cho vùng chọn tràn sang ô bên cạnh hay hàng khác, báo sự kiện chọn và mở Selection Menu (design, quyết định 2). Nếu không đạt: dừng change và báo lại, không làm tiếp nhóm 2
- [x] 1.2 Ghi số đo gốc trước khi sửa: footprint và `vmmap --summary` lúc start (cùng `spaces.json`, và với config trống), kết quả `cargo bench --bench frame_probe`, và ảnh chụp Parsed View và Focus Tab có đủ các trường hợp ở design quyết định 5. Lưu vào `openspec/changes/fewer-views-per-row/measurements.md`

## 2. Ô là một view

- [x] 2.1 Đổi `grid::cell` và `grid::text_cell` để style của ô (chiều rộng, padding, cắt ở mép, căn dọc) và vùng chọn đặt thẳng lên `Text` của ô; `row_id` chuyển sang `Text`, giữ nguyên tên
- [x] 2.2 Đổi `grid::parsed_row` dùng ô mới cho TIMESTAMP, SOURCE, LEVEL, MODULE, Field Column, Detected Field và MESSAGE
- [x] 2.3 Đổi hàng của Focus Tab (`focus_pane.rs`) dùng ô mới, kể cả ô `_` của Continuation Line (không chọn được)
- [x] 2.4 Kiểm tra vùng bấm và vùng kéo chọn của ô cao bằng hàng; nếu không thì thêm `h_full` hoặc `py` (design, Risks)

## 3. Gutter và đường kẻ cột

- [x] 3.1 `grid::gutter`: không thêm view tam giác Marker khi hàng không có Marker; giữ vị trí số dòng bằng padding
- [x] 3.2 `grid::gutter`: viền phải là `HAIR` (nhạt) và chỉ là viền nhấn khi hàng là dòng hiện tại (đường kẻ Gutter ở lại viền của view, xem design 4); bỏ viền phải TIMESTAMP ở từng hàng trong Parsed View và Focus Tab
- [x] 3.3 Thêm lớp đường kẻ cột (chỉ đường TIMESTAMP) (không nhận chuột) trong vùng cuộn ngang của Main View, vị trí đọc từ `w.widths`, vẽ trên các hàng
- [x] 3.4 Thêm lớp đường kẻ cột tương tự cho Focus Tab

## 4. Test

- [x] 4.1 Chạy và sửa cho qua các test liên quan: `cargo test --test cell_selection`, `--test shipped_row_ids`, `--test focus_pane`, `--test bottom_view`, `--test main_view_scroll`, `--test bookmarks`, `--test inspector`, `--test time_deltas`, `--test view_navigation`, `--test bottom_no_shift`
- [x] 4.2 Thêm test đếm view của một hàng thường và một hàng có Marker ở Parsed View và Focus Tab (spec view-memory, "Hàng không có view thừa")
- [x] 4.3 Thêm test các cột thẳng hàng: hàng có `日本語` trong MODULE và hàng ASCII có ô MESSAGE bắt đầu cùng vị trí ngang (spec parsed-view-fidelity, "Các cột thẳng hàng")

## 5. Đo và so

- [x] 5.1 Đo lại như 1.2 và ghi kết quả sau vào `measurements.md`, cạnh số gốc
- [x] 5.2 (so bằng dump headless thay cho ảnh chụp, xem measurements.md) So ảnh chụp trước và sau ở Parsed View và Focus Tab, ở màn hình 2× và 1×; ghi mọi khác biệt và sửa đến khi giống nhau
