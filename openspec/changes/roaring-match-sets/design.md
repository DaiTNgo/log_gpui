## Context

Sau `line-offset-index`, `lean-view-memory` và `memory-budget`, memory của một view đang mở tăng theo số dòng ở mức 17–29 byte mỗi dòng, và text nằm trên đĩa. Riêng tập dòng khớp vẫn là danh sách số dòng, mỗi phần tử 8 byte:

| Chỗ giữ | Kiểu hiện tại | Ghi chú |
|---|---|---|
| `Found::lines` (Scan) | `Vec<u32>` | các khối nối lại trong `scan_blocks` |
| `Search::matched_rows` | `Arc<Vec<usize>>` | tính lại từ `Found::lines` |
| `FilterPass::Rows` | `Arc<Vec<usize>>` | `merge_sorted(held, found_rows)` |
| `FilterScan::rows` | `Arc<Vec<usize>>` | dòng Scan của Filter phải đọc |
| `FocusFind::hits` | `Vec<usize>` | vị trí trong Focus Pane |

`Search::extend_matches` còn dựng `(from..len).collect::<Vec<usize>>()` cho mọi dòng mới chỉ để chia việc cho `par::filter`.

Số đo đã có từ spike (2026-10-25, 3 triệu dòng): với 33.781 Match, `Vec<u32>` tốn 131 KB còn Roaring 66 KB, dựng Roaring mất 0,14 ms. Roaring càng có lợi khi Match dày: một đoạn 65.536 dòng khớp gần hết chỉ tốn 8 KB bitmap, hoặc vài byte nếu các dòng khớp liền nhau (run).

## Goals / Non-Goals

**Goals:**
- Memory của tập kết quả không vượt 2 byte mỗi dòng của view, dù khớp bao nhiêu dòng.
- Kết quả người dùng thấy giữ nguyên: Match, số đếm, thứ tự, điều hướng, Focus Pane, Time Histogram.
- Chuyển Match, nhảy tới dòng và vẽ Focus Pane không chậm đi thấy được: dưới 1 ms cho một lần tra trên 100 triệu dòng.

**Non-Goals:**
- Không đổi cách Scan đọc text hay cách so khớp.
- Không dùng Roaring cho `row_ids`, `effective_ts` hay thứ tự gộp của Log Space. Đó là mảng theo dòng, không phải tập.
- Không lưu tập kết quả xuống đĩa.
- Không làm bloom filter theo dòng để bỏ qua khối khi Search (như bloom bits của lnav). Để change sau, nếu Scan lạnh trên file nhiều GB còn chậm.

## Decisions

### 1. Một kiểu `RowSet` bọc `roaring::RoaringBitmap`

`RowSet` nằm trong `log_core` (`row_set.rs`) và chỉ mở những thao tác app cần:
- `len`, `is_empty`, `contains`
- `iter`, `iter_from(row)`: duyệt tăng dần từ một dòng
- `nth(k)` qua `select`, `position(row)` qua `rank`
- `push(row)`: thêm dòng lớn hơn dòng cuối, cho file live
- `union_with`, `intersect`
- `memory_bytes`, cho probe và Memory Budget

Bọc lại thay vì dùng `RoaringBitmap` trực tiếp ở mọi nơi vì hai lý do. Chỗ gọi không phụ thuộc crate. Và nếu cần hơn 2³² dòng thì chỉ đổi bên trong sang `RoaringTreemap`.

*Thay thế đã cân nhắc:*
- `Vec<u32>`: giảm một nửa so với hiện tại nhưng vẫn tỷ lệ với số dòng khớp. Không đạt mục tiêu 2 byte mỗi dòng khi khớp dày.
- Bitset thường (1 bit mỗi dòng của view): luôn tốn 12,5 MB cho 100 triệu dòng kể cả khi chỉ khớp 10 dòng, và `rank` cần thêm bảng phụ. Roaring tự chọn mảng hoặc bitmap theo từng đoạn.
- Tự viết tập nén: không có lý do khi `roaring` 0.12 đã có trong `Cargo.lock`.

### 2. Vị trí trong danh sách dùng `rank` và `select`

Search giữ `current_match_idx`, và Focus Pane vẽ theo vị trí. Hiện chúng là chỉ số mảng. Với `RowSet`:
- Match thứ k là `select(k)`.
- Match gần nhất sau một dòng là `rank(row)` rồi `select`.
- Focus Pane đọc một trang bằng `iter_from(select(first))`, không gọi `select` cho từng dòng.

`select` của Roaring duyệt danh sách container rồi tìm trong một container, nên chi phí xấp xỉ log của số container, cộng tối đa 1.024 từ 64 bit. Task 1 đo con số thật trên 100 triệu dòng.

### 3. Scan trả `RowSet` theo khối, rồi hợp lại

`Matcher` trả `RowSet` của khối, tính theo số dòng của view chứ không theo vị trí trong khối. `scan_blocks` giữ `BTreeMap<usize, RowSet>` như hiện tại, và gộp các khối liền nhau đã xong. Vì khối không chồng nhau và tăng dần, phép hợp chỉ là nối container. `Found::append` của file live cũng là phép hợp.

`Found` gửi lên UI mỗi lần có tiến độ. Hiện mỗi lần nó clone `Vec`. Với `RowSet`, phần đã gộp được bọc trong `Arc` và chỉ khối mới bị clone.

### 4. Filter: hợp thay cho `merge_sorted`, giao thay cho lọc tay

- Dòng qua Filter không cần text (`held`) là `RowSet`.
- Dòng Scan tìm được là `RowSet`.
- `FilterPass::Rows` là hợp của hai tập.
- `FilterScan::rows`, các dòng phải đọc, là `RowSet`. Khi mọi dòng đều phải đọc thì nó là một run, gần như không tốn gì.
- Search trên dòng Filter đang hiện (requirement "Search chỉ tìm trên dòng Filter đang hiển thị") lấy giao giữa Match và `FilterPass`, rồi đổi sang vị trí hiển thị bằng `rank`.

`FilterPass::All` giữ nguyên: không có Filter thì không giữ tập nào (`view-memory`).

### 5. `extend_matches` không dựng danh sách dòng

Chia các dòng mới theo khoảng (`Range<usize>`) cho `par`, mỗi phần trả `RowSet`, rồi hợp lại. Bỏ `(from..len).collect()`.

### 6. Memory Budget đếm tập kết quả

`RowSet::memory_bytes` được cộng vào phần memory của view mà `memory-budget` và `view_memory_probe` báo. Như vậy Warm Tab Budget tính đúng tab có Filter.

## Risks / Trade-offs

- [`select` chậm hơn chỉ số mảng] → Chỉ gọi khi nhảy Match hoặc đổi trang, không gọi cho từng dòng lúc vẽ. Task 1 đo trước khi đổi chỗ gọi. Nếu chậm quá 1 ms thì giữ thêm một bảng `rank` thưa theo container.
- [Tập thưa, ít Match, tốn hơn `Vec<u32>` một chút do header container] → Với vài chục Match, chênh vài trăm byte. Không đáng kể.
- [Đổi kiểu lan ra `log_gpui` và `log_nsh`] → `RowSet` có `iter()` và `len()`, nên phần lớn chỗ đọc chỉ đổi kiểu. Làm theo từng chỗ, mỗi bước giữ test xanh.
- [View vượt 2³² dòng] → Không có file nào hiện tại tới mức đó. `RowSet` báo lỗi rõ thay vì cắt số, và có thể đổi sang `RoaringTreemap` bên trong.

## Migration Plan

1. Thêm `RowSet` và benchmark `select`, `rank`, `iter_from` trên 100 triệu dòng, khớp dày và khớp thưa.
2. Đổi Scan (`Matcher`, `Found`).
3. Đổi Search.
4. Đổi Filter, bỏ `merge_sorted`.
5. Đổi `FocusFind::hits` và Focus Pane.
6. Cập nhật `view_memory_probe` và Memory Budget.

Mỗi bước là một commit, có thể revert. Không có dữ liệu lưu cần chuyển: session chỉ giữ biểu thức Search và Filter, không giữ kết quả.

## Số đo (task 1.3, 2026-12-08)

`cargo test --release -p log_core --lib row_set_probe -- --ignored --nocapture`, view 100.000.000 dòng, mỗi số là trung bình của 2.000 lần tra:

| Tập | Số dòng | Memory | `get` (select) | `partition_point` (rank) | trang 60 dòng |
|---|---|---|---|---|---|
| 50% rải rác | 50.000.000 | 100 MB (1,0 B/dòng của view) | 0,79 µs | 0,41 µs | 0,75 µs |
| 0,001% rải rác | 1.000 | 48 KB | ~0 | 0,37 µs | 0,28 µs |
| một khoảng liền | 50.000.000 | 29 KB | 0,35 µs | 0,41 µs | 0,59 µs |

Mọi lần tra đều dưới 1 µs, xa ngưỡng 1 ms, nên không cần bảng `rank` thưa. `optimize()` trên tập 50% rải rác mất 0,45 ms.

## Điều chỉnh khi làm

- `Matcher` của Scan vẫn trả `Vec<u32>` cho một khối (tối đa 10.000 dòng). Đó là kết quả tạm, bỏ ngay sau khi gộp. Chỉ `Found::lines`, nơi các khối được gộp và giữ lại, là `RowSet`. Các khối được chèn thẳng vào một `RowSet`, nên không còn `BTreeMap` các khối. Mỗi lần báo tiến độ chỉ clone một `RowSet` đã nén, nên không cần `Arc` cho phần đã gộp như decision 3.
- Focus Pane vẫn giữ `focus_rows: Vec<FocusRow>` (24 byte mỗi dòng nó liệt kê). Kiểu này còn mang `FocusRow::Raw` của Raw View, nên chưa đổi được sang `RowSet` trong change này. Khi Search khớp gần mọi dòng, đây là phần lớn nhất còn lại. Để change sau, sau khi bỏ Raw View (quyết định 2026-12-07).
- `optimize()` được gọi một lần khi Scan xong (0,45 ms cho 100 triệu dòng), vì nó làm tập chứa khoảng dài (Time Range, Filter giữ phần lớn file) nhỏ đi.
