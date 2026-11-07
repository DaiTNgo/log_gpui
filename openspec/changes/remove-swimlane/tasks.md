## 1. Tầng vẽ và lệnh

- [x] 1.1 `src/ui/time_histogram.rs`: bỏ `LaneMenu`, `LaneRow`, `LanesProps`, `paint_lanes`, `LANE_HEIGHT`/`LANE_BAR`/`LANE_QUIET`, `NAMES_WIDTH` và phần lề histogram chừa cho tên làn; bỏ tham số `lanes` của `axis_area`; sửa chú thích đầu file (D5, D6)
- [x] 1.2 `src/app/view/mod.rs`: bỏ `render_swimlanes` và `.children(lanes)`
- [x] 1.3 `src/app/view/toolbar.rs`: bỏ nút Lanes
- [x] 1.4 `src/keymap.rs` và `src/app/commands.rs`: bỏ `Command::ToggleLanes` (`view.toggle_lanes`)
- [x] 1.5 `src/app/view_settings.rs`: bỏ `set_show_lanes`

## 2. Tầng app

- [x] 2.1 Xoá `src/app/swimlane.rs` và `mod swimlane` trong `src/app/mod.rs`
- [x] 2.2 `src/app/time_histogram.rs`: bỏ `CountKey.lanes`, `lanes_for`, `lanes_bounds`, `lanes_collapsed`, `lane_hover`, `lanes_shown`, `lane` trong `Pressed`, cùng các nhánh xử lý bấm/kéo/hover trên làn; histogram chỉ còn phụ thuộc `histogram_shown()`

## 3. Tầng đếm

- [x] 3.1 `src/time_histogram.rs`: bỏ `Lane`, `LaneBy`, `LaneSet`, `Lanes`, `LaneIds`, `RowValueIds`, `MAX_LANES` và việc chọn làn (D4)
- [x] 3.2 Bỏ `Alongside.lanes`, `Buckets.lanes`, tham số `tally` của `count`, tham số `lanes` của `append` và điều kiện "đổi có/không có làn" trong `append`
- [x] 3.3 Sửa mọi nơi gọi `count_buckets`/`append` (app, `tests/time_histogram_test.rs`, `examples/`) theo chữ ký mới

## 4. Tầng lưu

- [x] 4.1 `src/workspace/log_space.rs`: bỏ `lane_by`, `file_lane_by` và việc dọn `file_lane_by` khi gỡ file
- [x] 4.2 `src/workspace/state.rs` và `src/workspace/session.rs`: bỏ `show_lanes`; sửa test session hiện đang nhắc `show_lanes`
- [x] 4.3 Thêm test: một session JSON cũ có `show_lanes`, `lane_by` và `file_lane_by` vẫn đọc được, và lưu lại thì không còn các key đó (D3)
- [x] 4.4 Thêm test: `keymap.json` có `"view.toggle_lanes"` vẫn nạp được, còn các lệnh khác giữ phím đã gán (D3)

## 5. Test và docs

- [x] 5.1 Xoá `tests/swimlane_test.rs`
- [x] 5.2 Sửa chú thích nhắc `add-swimlane` trong `tests/log_name_column_test.rs`, `tests/filter_value_list_test.rs` và `tests/view_index_golden_test.rs`, nếu chúng còn nói tới Swimlane (Log Name Column và ngưỡng 1000 vẫn giữ)
- [x] 5.3 `CONTEXT.md`: bỏ mục **Swimlane** và **Lane By**
- [x] 5.4 Kiểm tra không đụng tới `src/index/view_rows.rs`, `src/timeline.rs`, `src/space_view.rs`, `src/app/live.rs` (chữ "lane" ở đó là các file khi trộn theo thời gian); `rg -i "swimlane|lane_by|show_lanes|ToggleLanes|LaneSet"` trong `src/` và `tests/` không còn kết quả
- [x] 5.5 `cargo build` sạch cảnh báo; chạy các test liên quan: `time_histogram_test`, `log_name_column_test`, `filter_value_list_test`, `view_index_golden_test`, test session và keymap
- [ ] 5.6 Mở app với session cũ có Swimlane: histogram trải hết chiều ngang, không còn nút Lanes, và Log Name Column vẫn bật/tắt và lọc được
