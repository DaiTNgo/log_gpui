## 1. Ghi và đọc từng phần, và số đo

- [x] 1.1 `write_to` / `read_from` cho `LineIndex`, `MetaTable` (cả `Runs` của Generation và Stream), `FilterIndex` (trừ `effective_ts`) và `FieldMaxChars` (decision 1, 3).
  - Mảng lớn ghi nguyên khối, little-endian.
  - `FilterIndex` dựng lại `effective_ts` từ `LineMeta::ts_us` khi đọc.
  - Test round-trip cho từng kiểu, kể cả rỗng, một dòng, cột không có giá trị, và cột đã vượt `MAX_DISTINCT`.
- [x] 1.2 `index_probe --cache` trên file 376 MB, 3.000.000 dòng: kích thước `index.bin`, thời gian ghi, thời gian đọc nóng và lạnh. Thử thêm nén zstd cho `row_ids` và `MetaTable`. Ghi số vào design.md và trả lời Open Question về nén.
  - Cổng: đọc nóng dưới 200 ms. Không đạt thì xem lại decision 3 (mmap, bỏ bớt phần lưu) trước khi đi tiếp.

## 2. Kho Index Cache

- [x] 2.1 `index/cache.rs`: thư mục `<app data>/index-cache/<fnv64 của path tuyệt đối>/`, quyền 0700; `meta.json` gồm path, `Fingerprint`, khoá nội dung (hash Log Format, `LineConfig`, `INDEX_CACHE_VERSION`, version của `log_core`) và thời điểm mở gần nhất (decision 2).
- [x] 2.2 Ghi atomic: `index.bin.part` rồi đổi tên, sau đó `meta.json`. Header có magic, version, số dòng, độ dài và CRC32 từng phần (`crc32fast`). Lỗi thì xoá `.part` và trả lỗi.
- [x] 2.3 Đọc có kiểm: path, khoá nội dung, CRC. Mọi lỗi trả "không có cache" và xoá thư mục.
  - Test: cache bị cắt ngắn, sai CRC, khác version, khác Log Format, khác Detected Fields, va chạm hash path đều trả "không có cache".

## 3. Mở file từ cache

- [x] 3.1 Ở chỗ bắt đầu Indexing của file local và Archive Entry trong `ui_model`, tìm cache trước (decision 5). So `Fingerprint` bằng cùng logic `changed_on_disk`.
- [x] 3.2 `Same`: đọc cache trên luồng nền, dựng `Indexed::from_data`, gửi một `Progress` đã xong. Có huỷ như Indexing.
- [x] 3.3 `Appended`: dựng từ cache rồi đọc tiếp phần ghi thêm bằng `read_more` / `add_more`, có tiến độ theo byte.
- [x] 3.4 `Replaced`, `Gone`, hay đọc lỗi: xoá cache, index như hiện tại.
- [x] 3.5 Test so view dựng từ cache với view index lại trên cùng file (decision 6): `LineMeta`, `row_ids`, giá trị cột, số đếm, Coverage, độ rộng cột, Search Matches, Time Histogram. Chạy với file có khoá, không khoá, có Continuation Line, có dòng rác; và với file được ghi thêm sau khi lưu.
- [x] 3.6 Test fixture "quên tăng version": một `index.bin` nhỏ đã commit cùng file log của nó; index lại phải cho cùng kết quả, nếu không thì test yêu cầu tăng `INDEX_CACHE_VERSION`.

## 4. Ghi ở nền

- [x] 4.1 Ghi khi Indexing kết thúc `Outcome::Done` và file đáng ghi (Indexing ≥ 1 s hoặc file ≥ 64 MB), trên một luồng riêng (decision 4).
- [x] 4.2 Ghi lại khi tab thành Dormant hoặc app đóng, nếu file đã được index thêm ≥ 10% từ lần ghi trước.
- [x] 4.3 Không ghi khi Indexing bị huỷ hay lỗi. Test: huỷ Indexing giữa chừng thì không có cache.

## 5. Dọn cache và Settings

- [x] 5.1 Xoá cache của file khi file rời Log Space, và khi Log Space bị xoá.
- [x] 5.2 Quét lúc khởi động, cạnh `remote::cache::sweep`: bỏ cache không có Log Space nào trỏ tới và cache không mở quá 14 ngày.
- [x] 5.3 Giới hạn tổng dung lượng (mặc định 1 GB): sau mỗi lần ghi, bỏ cache mở lâu nhất, trừ file thuộc tab đang mở.
- [x] 5.4 Settings: công tắc Index Cache (mặc định bật; tắt thì xoá `index-cache/` và không đọc, không ghi) và ô giới hạn dung lượng.
- [x] 5.5 Test cho 5.1–5.4 trên thư mục tạm.

## 6. Kiểm tra

- [x] 6.1 Chạy test của các module đã đổi (`index`, cache, chỗ load file trong `ui_model`, Settings) và `cargo clippy` sạch; `openspec validate persist-line-index` qua.
- [ ] 6.2 Thử bằng tay trong app trên file 376 MB và một file JSON lines không khoá được: mở, đóng app, mở lại (đo thời gian tới khi đủ Filter Values), ghi thêm dòng khi app đóng rồi mở lại, rotate file, đổi Log Format, xoá `index-cache/` khi app đang chạy.
- [ ] 6.3 Build và thử trên Windows: định danh file trong `Fingerprint`, đổi tên atomic khi file đích đang mở ở cửa sổ khác.
