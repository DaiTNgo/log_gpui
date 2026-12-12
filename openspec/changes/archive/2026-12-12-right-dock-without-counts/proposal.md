## Why

Right dock đang hiện nhiều con số: số dòng cạnh mỗi giá trị Filter, số giá trị riêng biệt cạnh mỗi cột, "2 conditions on", "312 of 48 210 lines", "3 shown", số dòng cạnh mỗi Detected Field. Người dùng không cần chúng để lọc, và chúng làm mục Filter và Columns rối. Mục Filter cũng thiếu cách gỡ hết điều kiện một lần và cách xoá nhanh Time Range.

## What Changes

- **Bỏ mọi số đếm trong mục Filter**: số dòng cạnh giá trị, số giá trị riêng biệt trong danh sách chọn cột, "N conditions on" ở dòng đầu, và dòng "Focus Pane: N of M lines" ở cuối. **BREAKING**
- **Bỏ mọi số đếm trong mục Columns**: "N shown" ở dòng đầu và số dòng cạnh mỗi Detected Field. **BREAKING**
- Dòng đầu mục Filter chỉ ghi "paused" khi Filter đang tạm tắt.
- **"Clear all"** ở dòng đầu mục Filter: gỡ mọi điều kiện và Time Range, có Undo.
- **Nút × cho Time Range**: xoá cả hai ô Từ và Đến.
- **Chip ở status bar** ghi "Filter" hoặc "Filter paused", không kèm số.
- Nhãn "+N hidden" ở Column Header giữ số (nằm ngoài right dock, và là thứ báo có cột ẩn).

Số hàng khớp cạnh mỗi Highlight Rule được bỏ trong `highlight-rule-editing` (cùng requirement "Mục Highlights").

**Ngoài phạm vi:**
- Cách Filter tính kết quả, ngưỡng 1000 giá trị, Hide Mode, Custom Value.
- Số dòng ở thanh Find của Focus Tab (`focus-tab-details`): đó là nơi duy nhất còn cho biết bao nhiêu dòng qua.
- Bật tắt từng điều kiện, lưu bộ Filter có tên.

## Capabilities

### New Capabilities

(không có)

### Modified Capabilities

- `log-filter`: bỏ các requirement về số đếm, sửa "Tạm tắt Filter" và "Thẻ Filter dạng tóm tắt", thêm "Clear all" và xoá Time Range.
- `column-visibility`: thêm requirement mục Columns không hiện số đếm.

## Impact

- `crates/log_nsh/src/right_dock.rs`: `summary`, dòng "Focus Pane: …", `fmt_count` cạnh giá trị, danh sách chọn cột, "N shown", số của Detected, chip status bar; thêm "Clear all" và × của Time Range.
- `crates/log_nsh/src/filter_hl.rs`: hàm gỡ mọi điều kiện (có Undo); số đếm vẫn dùng nội bộ để sắp thứ tự giá trị.
- `crates/log_nsh/tests/filter_highlights.rs`, `columns`, `smoke.rs` (đang đọc "3 shown").
- `CONTEXT.md`: Filterable Column, Filter Value, Detected Field (bỏ phần nói về số đếm hiển thị).
