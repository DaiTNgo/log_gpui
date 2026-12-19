## Why

Quy tắc 43 (Text Stays On Disk) và quy tắc 44 (Only The Open Tab Reads) nói: dòng một Remote File hoặc Remote Command nhận được nằm trên đĩa trong Remote Cache, đọc qua Line Index như file local; Dormant Tab chọn lại thì hiện ngay các dòng đó từ Remote Cache, rồi chỉ đọc phần mới trên Device. log_nsh chưa làm vậy (ticket `.scratch/devices-review/issues/15`, đọc code ngày 2026-12-15):

- **Text nằm trong RAM.** `LiveFile` (`crates/log_nsh/src/live/held.rs`) giữ mọi dòng trong `source: Arc<BytesSource>`, rồi index trên đó. `prepend` và `drop_oldest` chép toàn bộ byte sang một `Vec` mới rồi index lại. Mỗi lần cắt Live Window hay đọc thêm dòng cũ, memory lên tới khoảng gấp đôi phần text.
- **Warm Tab tốn budget vì text.** `warm::estimate` cộng `live::held_bytes` (text trong RAM) vào Line Index. Vì vậy một tab Live bị rời làm đầy Warm Tab Budget nhanh hơn nhiều so với một tab Static cùng số dòng.
- **Dormant làm mất dòng.** `live::let_go` bỏ hẳn `LiveSpace` và đóng source. Chọn lại tab thì `live::reopen` follow lại từ Starting Time hoặc từ dòng cuối. Nên:
  - dòng ghi trong lúc Dormant mà nằm ngoài phần tail đọc lại thì không bao giờ được đọc;
  - các dòng đã giữ phải tải lại từ Device;
  - Bookmark của chúng thành "no longer held".
- **log_core có sẵn phần source, nhưng thiếu phần ghi.**
  - Phần source còn nguyên: `SourceEvent::Checkpoint`, `RemoteFileSource::resume` (`ResumeFrom`, kiểm hash khối trong `live/remote.rs`) và `RemoteCommandSource::previous`.
  - `remote/cache.rs` chỉ còn meta, `remove`, `list` và `sweep`. Phần ghi bị cắt khi prune (`eb9f9929`, solid-kiss-refactor 04). `live/cached.rs` (`CachedFile`) bị xoá (`a3d2000c`). Test của chúng bị xoá cùng `crates/log_gpui` (`dc1a5fb8`).
  - Task 9.4 của `remote-local-cache` (đo với một Remote File 1.000.000 dòng) chưa làm.

## What Changes

- **Khôi phục phần ghi của `RemoteCache` trong log_core**, lấy từ lịch sử git (`eb9f9929^`), không viết lại:
  - ghi nối, chèn lên trên, Generation mới;
  - cắt từ trên (`drop_top`) và từ dưới (`drop_bottom`), Clear;
  - Checkpoint, độ dài byte gốc của từng dòng (`.lens`), `chain`.
  
  Cùng với đó khôi phục `ChainSource::new`/`push`/`freeze` và `OffsetSource` trong `index/source.rs`. Test lấy lại từ `dc1a5fb8^:crates/log_gpui/tests/remote_cache_test.rs`. `CachedFile` không được khôi phục: log_nsh giữ model của nó (decision 1).
- **Remote File và Remote Command của log_nsh ghi dòng vào Remote Cache.**
  - `LiveFile` đọc Line Index qua chuỗi segment trên đĩa thay vì `BytesSource`.
  - Dòng mới: ghi nối rồi `IndexedFile::extend`, như bây giờ.
  - Cắt Live Window, Backfill, Load more, Rotated File và Clear: thao tác trên segment rồi index lại từ đĩa, không chép byte trong RAM.
  - Local Live File không đổi (decision 2).
- **Dormant Tab mở lại từ Remote Cache.**
  - Lúc thành Dormant: `LiveSpace` ở lại, ở trạng thái ngủ. Source đóng; Line Index và build bị bỏ. Cache, Break, chỗ đứng của từng dòng (`first`), Checkpoint và Bookmark được giữ.
  - Chọn lại tab: cache được index ở nền và các dòng hiện ngay. Source mới mở với `ResumeFrom` từ Checkpoint cuối, nên chỉ đọc phần ghi sau đó.
  - File đã bị rotate hoặc cắt trong lúc Dormant: có Break "rotated" hoặc "truncated", rồi file mới được đọc như lần đầu.
- **Remote Command:** output ghi vào Remote Cache, để text ra khỏi RAM. Live Log Space có Remote Command không bao giờ Warm hay Dormant (ADR-0026), nên không có "previous run" để mở lại.
- **Vòng đời của Remote Cache:**
  - Cache bị xoá khi:
    - file rời Log Space;
    - Edit… làm nó thành file khác, hoặc đổi Starting Time (đọc lại từ đầu);
    - tab cuối của Log Space đóng;
    - Log Space bị xoá;
    - app tắt.
  - Lúc mở, app xoá mọi thư mục còn sót.
  - Warm Tab và Dormant Tab giữ cache của chúng.
- **Ghi cache lỗi** (đĩa đầy, thư mục không ghi được): app báo một notice, file đó ngừng đọc, các dòng đã có vẫn xem được. Không quay về giữ dòng trong RAM.
- **Warm Tab Budget:** một tab Live chỉ tính Line Index, không tính text.
- **Save output** của Remote Command chép từ đĩa, không dựng cả output trong RAM.
- **Đo** RSS, thời gian index lại khi cắt hoặc chèn, và thời gian mở lại Dormant Tab, với Live Window 100.000 và 1.000.000 dòng. Phần đo này thay task 9.4 của `remote-local-cache` (làm trên log_nsh, vì log_gpui đã bị xoá).
- **Không đổi trong change này:**
  - Live Window mặc định vẫn 100.000 dòng, chờ kết quả đo;
  - Load more và Back to Live Window vẫn có;
  - số dòng trên gutter vẫn như hiện tại.

## Capabilities

### New Capabilities
<!-- none: Remote Cache behaviour is specified as requirements of live-log-space -->

### Modified Capabilities
- `live-log-space`: requirement mới (ADDED) cho:
  - dòng Remote nằm trên đĩa;
  - Dormant Tab mở lại từ Remote Cache;
  - vòng đời của Remote Cache;
  - ghi cache lỗi;
  - Remote Command ghi vào cache.
  
  Requirement "Đóng và mở lại tab của Live Log Space" giữ nguyên, vì nó đã nói tab cuối đóng thì bỏ Remote Cache.

## Impact

- **log_core:**
  - `crates/log_core/src/remote/cache.rs`: khôi phục API ghi;
  - `crates/log_core/src/index/source.rs`: `ChainSource::new`/`push`/`freeze`, `OffsetSource`;
  - `crates/log_core/src/live/remote.rs`: tạo `ResumeFrom` từ `cache::Checkpoint`, và `held_start` cho Load more sau khi resume;
  - test mới `crates/log_core/tests/remote_cache_test.rs`.
- **log_nsh:**
  - `crates/log_nsh/src/live/held.rs`: kho text của `LiveFile`, trạng thái ngủ của `LiveSpace`;
  - `crates/log_nsh/src/live/mod.rs`: `follow_open`, `let_go`, `reopen`, `stop`, `save_output`, `held_bytes`;
  - `crates/log_nsh/src/live/edit.rs`: `reread`, `swap`;
  - `crates/log_nsh/src/live/picker.rs`: `reopen_glob`, `regroup`;
  - `crates/log_nsh/src/warm.rs`: `estimate`;
  - `crates/log_nsh/src/device/remote.rs`, `device/ssh.rs`, `device/fake.rs`: follow có `ResumeFrom`, FakeRemote gửi Checkpoint;
  - `crates/log_nsh/src/saved.rs` hoặc `space_cleanup.rs`: xoá cache khi `on_app_quit` và lúc mở app.
- **Lưu trữ:** thư mục mới `<cache dir>/remote-cache/run-<pid>/<space id>/<fnv64>/` (dưới `picker::cache_dir()`), quyền 0700, chỉ sống trong một lần chạy app.
- **Test:**
  - `crates/log_nsh/tests/live_rule44.rs` (Dormant mở lại từ cache), `live.rs`, `live_edit.rs`, `live_save_output.rs`, `live_bookmarks.rs`, `cache_folder.rs`;
  - unit test trong `held.rs`.
- **Tài liệu:**
  - `CONTEXT.md`: Warm Tab (xem Open Question 2), quy tắc 43 (nói rõ Local Live File của log_nsh còn giữ dòng trong memory);
  - `openspec/changes/remote-local-cache/tasks.md` 9.4: ghi là được thay bằng change này;
  - ticket 15.
