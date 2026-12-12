## 1. `RowSet` và số đo

- [x] 1.1 Thêm `roaring` làm dependency trực tiếp của `log_core`, cùng phiên bản đã có trong `Cargo.lock` (0.12).
- [x] 1.2 `log_core/src/row_set.rs`: `RowSet` bọc `RoaringBitmap` (decision 1).
  - Thao tác: `len`, `is_empty`, `contains`, `iter`, `iter_from(row)`, `nth(k)`, `position(row)`, `push(row)`, `union_with`, `intersect`, `memory_bytes`.
  - Dòng vượt `u32::MAX` thì trả lỗi rõ, không cắt số.
  - Test: so mọi thao tác với `Vec<usize>` trên tập ngẫu nhiên, tập rỗng, tập một dòng, tập liền nhau và tập vượt ranh giới 65.536.
- [x] 1.3 Benchmark trong `crates/log_gpui/examples/index_probe.rs` (hoặc một probe mới): `nth`, `position`, `iter_from` một trang 60 dòng, trên 100.000.000 dòng với khớp 50%, khớp 0,001% và một khoảng liền nhau. Có và không có `run_optimize()`. Ghi số vào design.md.
  - Cổng: mỗi lần tra dưới 1 ms. Không đạt thì làm bảng `rank` thưa (Risks) trước khi đi tiếp.

## 2. Scan

- [x] 2.1 `scan_blocks` chèn kết quả từng khối vào một `RowSet`; `Matcher` vẫn trả `Vec<u32>` cho một khối (xem "Điều chỉnh khi làm" trong design.md).
- [x] 2.2 `Found::lines` thành `RowSet`; `Found::append` là phép hợp. Mỗi lần báo tiến độ clone một `RowSet` đã nén (không cần `Arc`, xem design.md).
- [x] 2.3 Cập nhật `tests/scan_test.rs` và các matcher ở `ui_model/query/search.rs`, `ui_model/query/filter.rs`. Kết quả phải giống hệt trước, kể cả khi huỷ giữa chừng và khi khối lỗi.

## 3. Search

- [x] 3.1 `Search::matched_rows` thành `RowSet`. `next_match`, `prev_match`, `current_match_pos` và việc chọn Match gần nhất sau dòng đang chọn dùng `nth` và `position` (decision 2).
- [x] 3.2 `extend_matches` chia dòng mới theo khoảng cho `par`, không dựng `(from..len).collect()` (decision 5).
- [x] 3.3 Search trên dòng Filter đang hiện: giao Match với `FilterPass`, đổi sang vị trí hiển thị bằng `position`.
- [x] 3.4 Chạy test của Search và Bottom View (`ui_model_query_*`); số Match, vị trí và quay vòng phải không đổi.

## 4. Filter

- [x] 4.1 `FilterPass::Rows` giữ `Arc<RowSet>`. `PassFrom` và `iter_from_pos` đọc qua `RowSet`. `FilterPass::All` giữ nguyên.
- [x] 4.2 `FilterScan::held` và `FilterScan::rows` thành `RowSet`; kết quả là `held ∪ found`. Bỏ `merge_sorted` (decision 4).
  - `FilterScanRun::packed` (`Vec<u64>`, vị trí trong file của từng dòng phải đọc) vẫn giữ: Scan cần tra vị trí theo khối, và nó chỉ sống trong lúc Scan chạy.
- [x] 4.3 `evaluate`, `evaluate_split`, `evaluate_from` trả `RowSet`. Dòng live mới dùng `push`.
- [x] 4.4 Chạy test của Filter, Time Range và Hide Mode; danh sách dòng và số đếm phải không đổi.

## 5. Bottom View và các chỗ đọc khác

- [x] 5.1 `FocusFind::hits` thành `RowSet`.
- [x] 5.2 `ui_model/app/focus.rs`, `ui_model/app/histogram.rs`, `ui_model/histogram/model.rs` đọc qua `iter`, `iter_from` và `nth`, không lấy slice.
- [x] 5.3 Sửa các chỗ đọc ở `log_gpui` (`app/search.rs`, `app/focus.rs`, `ui/canvas.rs`, `app/view/status_bar.rs`, `app/view/focus_pane.rs`) và `log_nsh`. `cargo check` cả workspace qua.

## 6. Đo và kiểm tra

- [x] 6.1 `view_memory_probe`: thêm phần Search khớp dày, Search khớp thưa và Filter một khoảng liền nhau; báo byte mỗi dòng của view và vượt giới hạn 2 B/dòng nếu có.
  - Đã làm: phần "result sets" của view `space1`. Filter dùng Level = ERROR (mỗi dòng thứ tư) thay cho một khoảng liền: đó là trường hợp tốn nhất cho Roaring. Số đo, 3.000.000 dòng: Search khớp mọi dòng 1,7 KB (0,001 B/dòng; trước đây `Vec<usize>` 24 MB), Search `"user=42 "` 33.781 dòng 26 KB, Filter 750.000 dòng 3,0 MB (1,0 B/dòng).
- [x] 6.2 Cộng `RowSet::memory_bytes` vào memory của view mà Memory Budget đếm (decision 6).
  - Không cần đổi: Warm Tab Budget chỉ đếm Line Index của file (`memory_of` trong `app/live.rs`). Tập kết quả thuộc view của tab đang mở và được tính lại khi đổi tab, nên không nằm trong phần Warm Tab giữ. `FilterPass::memory_bytes` có sẵn cho probe.
- [x] 6.3 Chạy test của các module đã đổi (Scan, Search, Filter, Bottom View, histogram) và `cargo clippy` sạch; `openspec validate roaring-match-sets` qua.
  - Đã chạy: `log_core` lib và 10 binary test `ui_model_query_*`, `ui_model_focus_*`, `ui_model_histogram_model`, `ui_model_sources_live_test`; 48 binary test của `log_gpui` có dùng Search, Filter, Scan, Bottom View hay histogram. Tất cả qua. Không chạy cả bộ test, không chạy test sshd. Clippy không có cảnh báo mới ở phần đã sửa.
- [ ] 6.4 Thử bằng tay trong app trên file 376 MB: Search `INFO`, Search một id hiếm, Filter Level, Time Range, nhảy Match qua lại, Bottom View cuộn tới cuối. Ghi RSS trước và sau change.
