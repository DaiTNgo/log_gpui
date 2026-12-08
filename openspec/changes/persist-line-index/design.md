## Context

Indexing (`index/indexing.rs`) đọc file theo khối trên nhiều luồng và dựng `IndexedData`:
- `FileIndex`: `LineIndex` (khối 128 dòng + varint, khoảng 1,3 B/dòng) và `MetaTable` (`LineMeta` mỗi dòng: thời gian, khoảng cách tới Parent Line, level, cờ; cùng `Runs` của Generation và Stream).
- `FilterIndex`: các `ColumnIndex` (`row_ids` 2 B/dòng mỗi cột có giá trị, bảng giá trị, số đếm), `effective_ts`, Coverage, `kv_counts`.
- `FieldMaxChars`: độ rộng cột.

Số đo trên 376 MB, 3 triệu dòng, 12 nhân: 0,44 s có khoá, 2,28 s không khoá. Line Index cộng `LineMeta` tốn 17,2 B/dòng, `row_ids` khoảng 12 B/dòng.

`IndexedFile` đã có `Fingerprint` (định danh file, độ dài đã index, hash FNV của 4 KiB đầu và 4 KiB cuối) và `changed_on_disk`. Hàm này trả `Same`, `Appended`, `Replaced` hoặc `Gone`. Live tail và Warm Tab (`memory-budget`) đã dùng nó để quyết định đọc tiếp hay index lại. Đọc tiếp phần ghi thêm đã có (`read_more`, `add_more`).

Các cache trên đĩa đã có: `remote-cache/` và `archive-cache/`. Cả hai dọn lúc khởi động và có thể xoá bất kỳ lúc nào.

## Goals / Non-Goals

**Goals:**
- Mở lại một file đã index mà không đổi: view đầy đủ (Filter Values, số đếm, Time Histogram) trong vòng 200 ms cho 3 triệu dòng, không phụ thuộc có khoá hay không.
- File chỉ được ghi thêm: chỉ index phần mới.
- Kết quả dựng từ cache giống hệt index lại, từng dòng.
- Cache hỏng, cũ hay lệch không bao giờ làm sai view: trường hợp xấu nhất là index lại như hiện tại.

**Non-Goals:**
- Remote File và Remote Command. Remote Cache đã giữ text trên đĩa; lưu Line Index cho nó để change sau, cùng cách này.
- Lưu kết quả Search, Filter, màu Highlight Rule. Chúng tính lại nhanh từ index.
- Lưu thứ tự gộp của Log Space nhiều file. k-way merge 3 × 1 triệu dòng chỉ mất 23 ms.
- Lưu các Generation cũ của file live. Mở lại app chỉ index file hiện có ở path.
- Chia sẻ cache giữa các máy.

## Decisions

### 1. Lưu gì

Lưu `LineIndex`, `MetaTable`, `FilterIndex` (trừ `effective_ts`) và `FieldMaxChars`, cùng cờ `locked`.

`effective_ts` (8 B/dòng) được dựng lại từ `LineMeta::ts_us` lúc đọc cache: một lượt duyệt tuần tự, vài ms trên 3 triệu dòng. Lưu nó sẽ làm cache to gần gấp đôi.

*Thay thế đã cân nhắc:*
- Chỉ lưu `LineIndex` rồi dựng lại phần còn lại: vẫn phải parse mọi dòng, nên gần như không nhanh hơn index lại.
- Lưu `LineIndex` và `MetaTable`, dựng `FilterIndex` khi cần: Filter Values và số đếm lại phải chờ một Scan. Không đạt mục tiêu view đầy đủ.

### 2. Khoá của cache

Mỗi file có một thư mục `<app data>/index-cache/<fnv64 của path tuyệt đối>/`, quyền 0700, gồm `index.bin` và `meta.json`. `meta.json` ghi:
- path, để kiểm va chạm hash
- `Fingerprint` lúc ghi: định danh file, độ dài đã index, hash đầu, hash cuối
- **khoá nội dung**: hash của định nghĩa Log Format (hoặc "Auto-detect"), của danh sách Detected Fields đang bật (`LineConfig`), và `INDEX_CACHE_VERSION`
- thời điểm mở gần nhất, để dọn

`INDEX_CACHE_VERSION` là một hằng trong `index/cache.rs`. Nó phải tăng mỗi khi parser, bộ đọc nhanh hay cấu trúc `IndexedData` đổi kết quả. Test ở decision 6 bắt trường hợp quên tăng.

### 3. Định dạng file

`index.bin` là nhị phân tự viết, little-endian:
- header: magic, `INDEX_CACHE_VERSION`, số dòng, độ dài từng phần
- các phần theo thứ tự: `LineIndex`, `MetaTable`, `FilterIndex`, `FieldMaxChars`
- CRC32 (`crc32fast`) của mỗi phần

Mỗi kiểu có cặp hàm `write_to` / `read_from`. Mảng lớn (`lens` varint, `LineMeta`, `row_ids`) được ghi nguyên khối để đọc bằng một lần `read`.

*Thay thế đã cân nhắc:*
- `serde` + `bincode`/`postcard`: thêm dependency, và chậm hơn khi ghi mảng `Vec<u16>` lớn từng phần tử. Các kiểu hiện không derive `Serialize`.
- `mmap` thay cho đọc vào memory: nhanh khi mở, nhưng `IndexedData` còn lớn lên khi file live được ghi thêm, và các phần bị nén varint vẫn phải giải. Để sau nếu số đo cho thấy cần.
- Nén thêm bằng zstd: `row_ids` nén tốt, nhưng thêm dependency và thời gian giải nén. Đo ở task 1 rồi quyết (Open Questions).

### 4. Khi nào ghi

Ghi ở nền, trên một luồng riêng, khi:
- Indexing của file kết thúc với `Outcome::Done`, và file đáng ghi: Indexing mất ≥ 1 s hoặc file ≥ 64 MB.
- Tab của file thành Dormant, hoặc app đóng, mà file đã được index thêm ≥ 10% kể từ lần ghi trước. Như vậy log live không bị ghi lại liên tục.

Ghi ra `index.bin.part` rồi đổi tên, sau đó mới ghi `meta.json` (cũng atomic). Không ghi khi Indexing bị huỷ hay lỗi. Ghi đọc `IndexedData` qua `read_recursive`, như view.

### 5. Khi nào đọc

Ở mọi chỗ đang gọi `Indexing::start` cho một file local hay Archive Entry, hệ thống tìm cache trước:
1. Không có `meta.json`, path khác, khoá nội dung khác: index như hiện tại.
2. So `Fingerprint` trong `meta.json` với file trên đĩa, bằng cùng logic `changed_on_disk`:
   - `Same`: đọc `index.bin` trên luồng nền, kiểm CRC, dựng `Indexed::from_data`. View nhận `Progress` một lần, đã xong.
   - `Appended`: như `Same`, rồi đọc tiếp phần ghi thêm bằng `read_more` / `add_more`, có tiến độ theo byte.
   - `Replaced` hoặc `Gone`: xoá cache của file, index như hiện tại.
3. Đọc `index.bin` lỗi (CRC sai, thiếu, cắt ngắn): xoá cache, index như hiện tại, ghi một dòng log debug. Không báo người dùng.

Đọc cache chạy ở nền, có huỷ, giống Indexing. UI không chờ nó.

### 6. Kiểm đúng

- Test round-trip cho mỗi kiểu: `read_from(write_to(x)) == x`.
- Test so view dựng từ cache với view index lại trên cùng file: mọi `LineMeta`, `row_ids`, giá trị cột, số đếm, Coverage, độ rộng cột. Chạy trên file có khoá, không khoá, có Continuation Line và có dòng rác.
- Test "quên tăng version": một fixture `index.bin` nhỏ đã commit; nếu index lại fixture log cho kết quả khác cache mà `INDEX_CACHE_VERSION` chưa đổi thì test hỏng.

### 7. Dọn cache

- File rời Log Space, hay Log Space bị xoá: xoá thư mục cache của file.
- Khởi động: quét `index-cache/`, bỏ cache mà không Log Space nào trỏ tới path của nó, và cache không được mở quá 14 ngày. Cùng chỗ với `remote::cache::sweep`.
- Giới hạn tổng dung lượng, mặc định 1 GB: sau mỗi lần ghi, nếu vượt thì bỏ cache có thời điểm mở cũ nhất, trừ cache của file thuộc tab đang mở.
- Settings: công tắc Index Cache (mặc định bật; tắt thì xoá thư mục) và giới hạn dung lượng.

## Risks / Trade-offs

- [Parser đổi mà quên tăng `INDEX_CACHE_VERSION`, view hiện kết quả cũ] → Test fixture ở decision 6. Thêm version của crate `log_core` vào khoá nội dung, nên mỗi bản build mới ít nhất index lại một lần.
- [Hash 4 KiB đầu và cuối không bắt được ghi đè ở giữa file mà giữ nguyên kích thước] → Cùng giới hạn đã chấp nhận cho live tail (giống klogg). Fingerprint còn có định danh file (inode) và mtime, nên editor lưu file mới thường bị bắt.
- [Đọc cache 70 MB chậm trên ổ mạng hoặc ổ chậm] → Đo ở task 1. Nếu đọc cache chậm hơn index lại ước tính (theo byte/s của lần index trước, lưu trong `meta.json`) thì bỏ qua cache cho file đó.
- [Đĩa đầy] → Ghi lỗi thì bỏ qua và xoá `.part`. Giới hạn tổng dung lượng chặn cache lớn dần.
- [Hai cửa sổ app cùng ghi cache một file] → Ghi bằng đổi tên atomic, nên người đọc luôn thấy một bản đủ. Ai ghi sau thắng; cả hai bản đều đúng với Fingerprint của nó.
- [Cache chứa giá trị nhạy cảm từ log] → Quyền 0700, xoá cùng Log Space, dọn sau 14 ngày, và tắt được trong Settings.

## Migration Plan

1. Hàm ghi và đọc cho từng kiểu, round-trip test, và đo kích thước, thời gian ghi, thời gian đọc trên file 376 MB (`index_probe`).
2. `index/cache.rs`: khoá, `meta.json`, ghi atomic, đọc có kiểm.
3. Nối vào chỗ bắt đầu Indexing của file local và Archive Entry, theo decision 5.
4. Ghi ở nền theo decision 4.
5. Dọn cache và Settings.

Không đổi format session. Rollback: tắt công tắc hoặc revert; xoá `index-cache/` là đủ.

## Số đo (task 1.2)

`index_cache_probe` (bản release, 3.000.000 dòng như file 376 MB):

| | |
|---|---|
| `index.bin` | 69 MB, 23,1 B/dòng |
| Mở từ cache (đọc nóng, có kiểm CRC) | ~25 ms |
| Indexing lại, có khoá | 0,34 s |
| Indexing lại, không khoá được | 2,42 s |

Cổng "đọc nóng dưới 200 ms" đạt. Đọc lạnh (sau khi xoá page cache) chưa đo. Chưa thử zstd: đọc đã nhanh, nên Open Question về nén để lại tới khi kích thước thành vấn đề.

## Điều chỉnh khi làm

- `FilterIndex` lưu nguyên `effective_ts`, không dựng lại từ `LineMeta::ts_us` (decision 1): dựng lại cần đúng logic Continuation Line của Indexing, lưu thẳng thì chắc giống và chỉ tốn 8 B/dòng.
- Mã hoá tất định: HashMap ghi theo thứ tự khoá, `FieldMaxChars` đi qua `serde_json::Value`. Nhờ vậy test so được từng byte: cache mở ra, kể cả khi đọc tiếp phần ghi thêm, ra đúng các byte Indexing lại ghi (task 3.5). Search Matches, Time Histogram, Coverage và độ rộng cột dựng từ các phần đó, nên so byte là đủ.
- `Fingerprint` là định danh file (inode), độ dài, FNV của 4 KiB đầu và cuối; không có mtime. Đổi một byte giữa file mà giữ nguyên độ dài thì không bắt được, như live tail.
- File được ghi thêm nhiều hơn phần cache giữ thì index lại từ đầu: Indexing chạy trên mọi lõi nhanh hơn đọc tiếp tuần tự.
- Chưa làm việc "bỏ qua cache khi đọc cache chậm hơn index lại" (Risks): chưa có số đo trên ổ chậm.
- Dọn cache theo `meta.path`: giữ cache của file local mà một Log Space nào đó trỏ tới, và Archive Entry đã giải nén còn trên đĩa (archive cache tự dọn chúng). Quét chạy lúc khởi động và mỗi khi `drop_unused_remote_caches` chạy (đóng tab, bỏ file, xoá Log Space, xoá Server).
- Settings là một nhóm nút Off / 256 MB / 512 MB / 1 GB / 4 GB thay vì công tắc cộng ô nhập. Off xoá `index-cache/`.
- Ghi lại khi file rời bộ nhớ (`let_file_go`, tức Dormant hay vượt Warm Tab Budget), không ghi lúc app đóng: app đóng thì lần mở sau đọc tiếp từ cache cũ, chỉ chậm hơn chút.

## Open Questions

- Có nén `row_ids` và `MetaTable` bằng zstd không? Quyết sau khi đo ở task 1: nếu cache nhỏ đi hơn một nửa mà đọc vẫn dưới 200 ms thì nén.
- Ngưỡng "đáng ghi" (1 s hoặc 64 MB) có hợp với máy Cloud PC không GPU của người dùng không? Ở đó Indexing chậm hơn, nên có thể hạ xuống.
- Có lưu cả thứ tự gộp của Log Space nhiều file khi số file lớn (Live Glob vài chục file) không?
