## 1. Ghi lại quyết định

- [x] 1.1 Viết ADR mới trong `docs/adr/` (số kế tiếp): một công tắc cột cho cả Main View và Bottom View, TIMESTAMP và MESSAGE luôn hiện; thay hai đoạn của ADR-0015
- [x] 1.2 Thêm dòng "Partly superseded by" ở đầu `docs/adr/0015-log-format-is-the-only-way-to-define-columns.md`
- [x] 1.3 Sửa `CONTEXT.md`: Parsed View, Unified Canvas, Column Header, Bottom View, Source Column (bỏ "always shows every column", "cannot be hidden", "hiding one here never hides it in the Canvas")

## 2. Trạng thái cột

- [x] 2.1 Bỏ field `message` khỏi `Cols` (`crates/log_nsh/src/state.rs`) và mọi chỗ đọc nó (`grid.rs`, `focus_pane.rs`, `right_dock.rs`)
- [x] 2.2 Gắn `Cols` và danh sách Detected Field đang bật với Log Space: nạp vào `Ws.cols` / `Ws.det_cols` khi đổi tab, ghi lại khi đổi công tắc
- [x] 2.3 Lưu và đọc lại bộ cột của Log Space cùng chỗ Filter và Focus Tab của nó được lưu
- [x] 2.4 Mặc định cho Log Space mới: LEVEL, MODULE bật; SOURCE theo `sourceCol`; Detected Field tắt
- [x] 2.5 Ẩn một Sticky Column thì bỏ ghim của nó (`log_nsh` chưa có Sticky Column: không có gì để bỏ ghim; ghi trong ADR-0021)

## 3. Mục Columns

- [x] 3.1 Trong `right_dock.rs`, thay công tắc MESSAGE bằng ghi chú "always shown"
- [x] 3.2 Sửa số "N shown" ở đầu mục Columns cho khớp (MESSAGE luôn tính)

## 4. Bottom View vẽ Detected Field

- [x] 4.1 Cho `focus_pane::row` nhận danh sách Detected Field đang bật và vẽ ô của chúng, cùng thứ tự với `grid::parsed_row`
- [x] 4.2 Truyền `w.det_cols` cho `column_header` của Bottom View thay cho `&[]`
- [x] 4.3 Kiểm tra Export lines và Copy của Bottom View vẫn chép nguyên dòng lưu

## 5. Dấu hiệu và menu của Column Header

- [x] 5.1 Thêm nhãn "+N hidden" ở cuối `column_header` (cả hai view); bấm mở right dock ở mục Columns
- [x] 5.2 Tính N: cột cố định đang tắt, SOURCE chỉ khi Log Space có từ hai file, không tính Detected Field chưa từng bật
- [x] 5.3 Thêm menu chuột phải cho Column Header: "Hide column" (không có trên TIMESTAMP, MESSAGE) và "Columns…"
- [x] 5.4 Đưa thao tác ẩn cột vào Undo (⌘Z)

## 6. Test

- [x] 6.1 Test: tắt LEVEL ở mục Columns thì cột biến khỏi cả `columns` và `fp-columns`; bật lại thì hiện
- [x] 6.2 Test: mục Columns không có công tắc cho TIMESTAMP và MESSAGE
- [x] 6.3 Test: bật một Detected Field thì cột hiện ở cả hai view
- [x] 6.4 Test: Filter và Highlight Rule cho cùng kết quả khi cột của chúng bị ẩn
- [x] 6.5 Test: "+N hidden" đúng số, bấm mở mục Columns, không hiện khi không có cột bị tắt
- [x] 6.6 Test: "Hide column" từ header, Undo hiện lại, header MESSAGE không có "Hide column"
- [x] 6.7 Test: bộ cột nhớ theo từng Log Space và qua lần mở lại
- [x] 6.8 Sửa `crates/log_nsh/tests/smoke.rs` nếu bước bấm `col-module` đổi kết quả mong đợi (không cần: vẫn "3 shown")
- [x] 6.9 Chạy các test của `log_nsh` liên quan tới cột, Filter và Bottom View (không chạy cả bộ)

## 7. Kiểm tra

- [x] 7.1 Chạy `openspec validate hide-columns-in-main-view`
