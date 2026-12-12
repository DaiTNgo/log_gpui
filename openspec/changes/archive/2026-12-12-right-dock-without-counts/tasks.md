## 1. Mục Filter

- [x] 1.1 Trong `right_dock.rs`, bỏ `fmt_count(n)` cạnh mỗi giá trị; giữ thứ tự theo tần suất
- [x] 1.2 Danh sách "+ Filter by column": chỉ tên cột; cột vượt ngưỡng mờ kèm "too many values", không kèm số
- [x] 1.3 `summary` ở dòng đầu: không ghi gì khi đang chạy, "paused" khi tạm tắt; chuyển "No conditions — every line shows" xuống thân mục làm câu trạng thái rỗng
- [x] 1.4 Xoá dòng "Focus Pane: every line (N)" / "Focus Pane: N of M lines"
- [x] 1.5 Thêm "Clear all" ở dòng đầu: hàm trong `filter_hl.rs` bỏ mọi giá trị, Custom Value, Hide Mode, Time Range và tạm tắt; giữ các cột đã thêm; đưa vào Undo
- [x] 1.6 Thêm nút × cho hàng Time Range, có Undo

## 2. Status bar và Columns

- [x] 2.1 Chip status bar: "Filter" / "Filter paused", bỏ số; giữ tooltip mô tả điều kiện
- [x] 2.2 Mục Columns: bỏ "N shown" ở dòng đầu
- [x] 2.3 Mục Columns: bỏ số dòng cạnh Detected Field; giữ thứ tự theo số dòng

## 3. Test

- [x] 3.1 Test mục Filter không có số cạnh giá trị, ở dòng đầu và ở cuối mục
- [x] 3.2 Test thứ tự giá trị theo tần suất và không đổi khi cột khác có điều kiện
- [x] 3.3 Test cột vượt ngưỡng: mờ, "too many values", không thêm được
- [x] 3.4 Test "Clear all": gỡ hết, giữ cột, Undo, không hiện khi Filter rỗng
- [x] 3.5 Test × của Time Range: xoá, Undo, gỡ được Time Range đặt từ histogram, không hiện khi trống (log_nsh chưa có kéo trên histogram: × xoá `time_from`/`time_to`, cũng là chỗ histogram sẽ ghi; test gõ tay)
- [x] 3.6 Test chip "Filter" và "Filter paused" không có số
- [x] 3.7 Test mục Columns không có "N shown" và không có số cạnh Detected Field; "+N hidden" vẫn có số
- [x] 3.8 Sửa `crates/log_nsh/tests/smoke.rs` và các test đang đọc "N shown", "Filter · N", "Focus Pane: …"
- [x] 3.9 Chạy `filter_highlights`, test cột và `smoke` của `log_nsh`, không chạy cả bộ

## 4. Tài liệu

- [x] 4.1 Sửa `CONTEXT.md`: Filterable Column (bỏ "with its distinct count"), Filter Value (bỏ "with counts added together" ở phần hiển thị), Detected Field (bỏ "with its line count"), Filter (chip ở status bar)
- [x] 4.2 Chạy `openspec validate right-dock-without-counts`
