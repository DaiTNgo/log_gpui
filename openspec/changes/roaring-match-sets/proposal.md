## Why

Line Index và metadata chỉ tốn khoảng 17–29 byte mỗi dòng, nhưng tập dòng khớp của Search và Filter thì vẫn tốn 8 byte mỗi dòng khớp. Chúng được giữ dưới dạng `Vec<usize>`:
- `Search::matched_rows`
- `FilterPass::Rows`
- `FilterScan::rows`, danh sách dòng mà Scan của Filter phải đọc
- `FocusFind::hits`

Một Search khớp phần lớn file (ví dụ `INFO`, hay tên một service) trên 100 triệu dòng giữ tới 800 MB, gấp nhiều lần cả Line Index. Requirement "Memory của một view đang mở theo số dòng" (`view-memory`) vì vậy chỉ đúng khi chưa có Filter hay Search.

Spike của `line-offset-index` (2026-10-25) đã chốt "Tập kết quả của Scan dùng Roaring bitmap", nhưng phần làm thật vẫn dùng `Vec<u32>` rồi đổi sang `Vec<usize>`.

## What Changes

- **Một kiểu tập dòng chung, `RowSet`, dựa trên Roaring bitmap (crate `roaring`).**
  - `RowSet` thay cho `Vec<usize>` ở mọi chỗ giữ tập dòng khớp: kết quả Search, `FilterPass::Rows`, tập dòng Filter cần quét, hit của Focus Find.
  - Kết quả của một khối Scan (`Matcher`, `Found::lines`) cũng là `RowSet`. Các khối được hợp lại, không nối vector.
- **Thao tác theo vị trí vẫn nhanh.** Search và Bottom View cần "Match thứ k" và "dòng này là Match thứ mấy". `RowSet` dùng `select` và `rank` của Roaring thay cho chỉ số mảng và `binary_search`.
- **Kết hợp tập bằng phép toán tập hợp.** Filter gộp phần đã có trong RAM với phần Scan tìm được bằng phép hợp, thay cho `merge_sorted`. Search trên dòng Filter đang hiện dùng phép giao.
- **Dòng mới của file live** được thêm vào cuối tập như hiện tại. Roaring thêm số tăng dần với chi phí rẻ.
- **Giới hạn memory mở rộng ra cả khi có Search và Filter.** `view-memory` thêm một requirement: khi có Search và Filter, memory của tập kết quả SHALL không vượt 2 byte mỗi dòng của view, dù khớp bao nhiêu dòng.
- Không có thay đổi nào người dùng thấy: Match, số đếm, thứ tự và điều hướng giữ nguyên.

## Capabilities

### New Capabilities
<!-- Không có. -->

### Modified Capabilities
- `view-memory`:
  - Thêm requirement giới hạn memory của tập kết quả Search và Filter theo số dòng của view, không theo số dòng khớp.
  - Probe `view_memory_probe` thêm phần đo khi có Search và Filter khớp dày và khớp thưa.

## Impact

- **Code:**
  - `index/scan.rs`: `Matcher`, `Found`, `scan_blocks`, `read_block`
  - `filter.rs`: `FilterPass`, `PassFrom`
  - `search.rs`: `matched_rows`, `extend_matches`
  - `focus.rs`: `FocusFind::hits`
  - `ui_model/query/{filter,search}.rs`: `FilterScan`, `merge_sorted`
  - `ui_model/app/focus.rs`, `ui_model/app/histogram.rs`
  - các chỗ đọc ở `log_gpui` và `log_nsh`
- **Dependency:** `roaring` đã có trong `Cargo.lock` qua một crate khác; thêm nó làm dependency trực tiếp của `log_core`.
- **Giới hạn:** Roaring 32 bit chứa tối đa 2³² dòng trong một view. Đã đủ cho mọi file hiện có. Nếu cần hơn thì đổi sang `RoaringTreemap`, giao diện của `RowSet` không đổi.
- **Test:** test của Scan, Search, Filter và Bottom View đang so với `Vec`; chúng đổi sang so `RowSet::iter()`, kết quả phải giống hệt.
