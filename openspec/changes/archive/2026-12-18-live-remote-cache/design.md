## Context

Đọc code ngày 2026-12-15, sau khi `live-tab-watch` đã merge (87653594).

**Live của log_nsh hôm nay:**

- **Tạo file live.** `live::follow_open` (`crates/log_nsh/src/live/mod.rs`) tạo một `LiveFile` cho mỗi Remote File, Remote Command hoặc Local Live File. Source đến từ `device::remote().follow_from(d, f, window, start)`; trên SSH, `device/ssh.rs` tạo `RemoteFileSource { resume: None, .. }` hoặc `RemoteCommandSource { previous: Vec::new(), .. }`.
- **Text nằm trong RAM.**
  - `LiveFile` (`live/held.rs`) giữ text ở `source: Arc<BytesSource>`, và `parsed: ParsedFile` là `IndexedFile::index_now` trên đó.
  - `push`: `BytesSource::append` rồi `IndexedFile::extend`.
  - `set`: thay cả `BytesSource`, rồi index lại. `prepend` (Backfill, Earlier) và `drop_oldest` (cắt Live Window ở `keep_window`, khi vượt `window × 1,1`) đều đi qua `set`, sau khi chép `bytes()` ra một `Vec` mới.
  - `clear` gọi `set(Vec::new(), 0)`.
- **Chỗ đứng của dòng.** Break là `breaks: BTreeMap<usize, String>` theo vị trí. Chỗ đứng của một dòng giữa mọi dòng file đã giữ là `first + vị trí`, và chỉ tăng. Bookmark (`anchor_bookmarks`/`follow_bookmarks`) và dòng mới (`lines_since`) dựa vào chỗ đứng đó.
- **Pump.** `pump` và build chạy trên worker (`tick_space`), mỗi lượt tối đa `LINES_PER_PUMP` dòng mỗi file. `apply` bỏ qua `SourceEvent::Checkpoint`, `TotalLines` và `streams` (`_ => false`).
- **Warm.** `settle_reads`/`hide` Pause source của Live Log Space không ai đọc. `LiveSpace` vẫn nằm trong `SPACES`, kèm text và Line Index. `warm::estimate` = số dòng × `LINE_BYTES` + `live::held_bytes` (text).
- **Dormant.** `state::go_dormant` gọi `live::let_go`:
  - `let_go_lines` bỏ `LiveSpace` khỏi `SPACES`, đóng source, và chuyển Bookmark thành "no longer held";
  - kết nối được giữ khi còn tab của người dùng.
  
  Chọn lại thì `open_entry` gọi `live::reopen`. Hàm này follow lại từ `SourceSpec` (Starting Time hoặc dòng cuối), và Live Glob quét lại bằng `picker::reopen_glob`.
- **Đóng tab cuối.** `live::stop` bỏ hết và trả kết nối.

**log_core hôm nay:**

- **Source còn nguyên.**
  - `RemoteFileSource` gửi `Checkpoint { generation, inode, server_end, head_hash, tail_hash }`, tối đa mỗi 2 s, sau `read_new`. Vì vậy Checkpoint luôn đến sau `Append` mà nó tính.
  - Field `resume: Option<ResumeFrom>` làm việc sau (`remote.rs::resume`):
    - `stat`, đọc hai khối 4 KiB;
    - khớp thì đọc tiếp từ `server_end`, đặt `loaded = usize::MAX / 2` (không backfill);
    - không khớp thì gửi `Break` Rotated hoặc Truncated, rồi `open_tail`.
  - `ResumeFrom` có field private và không có constructor public.
- **`remote/cache.rs` thiếu phần ghi.** Chỉ còn `CacheMeta`, `Checkpoint`, `read_meta`, `remove`, `list`, `sweep`, `root_in`, `dir_for`; `RemoteCache` là `#[cfg(test)]`. Bản đầy đủ nằm ở `git show eb9f9929^:crates/log_core/src/remote/cache.rs`: `open(dir, server_id, target, segment_lines)`, `append_with`, `prepend_with`, `begin_generation`, `drop_top`, `drop_bottom`, `trim_to`, `clear`, `set_checkpoint`, `lens_of`, `chain`, `segment_paths`.
- **`index/source.rs`** còn `ChainSource`, nhưng không có constructor public. `ChainSource::new`/`push`/`freeze` và `OffsetSource` nằm ở `eb9f9929^`.
- **`CachedFile`** (`a3d2000c^:crates/log_core/src/live/cached.rs`, 804 dòng) theo model của log_gpui:
  - số dòng tạm cho tới `TotalLines`;
  - `BreakMark` trong `IndexedFile`;
  - `HoldMode`;
  - "previous run" của Remote Command.
- **Test cũ:** `dc1a5fb8^:crates/log_gpui/tests/remote_cache_test.rs` (16 test, chỉ dùng API của cache).

## Goals / Non-Goals

**Goals:**
- Text của Remote File và Remote Command trong log_nsh không nằm trong RAM. Chỉ còn Line Index, và Row Cache cho dòng đang hiện (quy tắc 43).
- Chọn lại Dormant Tab thì dòng hiện ngay từ cache, và chỉ phần mới được đọc từ Device: không thiếu, không lặp. Có Break khi file đã khác (quy tắc 44).
- Bookmark của dòng còn trong cache vẫn trỏ đúng dòng qua Warm và Dormant.
- Cắt Live Window, Backfill và Load more không còn chép text trong RAM.
- Giữ nguyên các hành vi đã có spec: Live Window, Load more, Back to Live Window, Clear, Break, Edit…, Live Glob, Gone, Watch, New Lines Sign.

**Non-Goals:**
- **Local Live File.** Nó vẫn giữ dòng trong `BytesSource` (Open Question 4). Dòng của nó đọc được từ chính file trên đĩa, nên đó là một việc khác.
- **Cache sống qua lần mở app sau** (L10: cache chỉ sống trong phiên).
- **"Previous run" của Remote Command.** Space có lệnh không bao giờ Dormant.
- **Cột Stream.** log_nsh chưa đọc `streams`; cache không ghi `.stream`.
- **Số dòng thật trên Server** (`first_line_no`, `TotalLines`).
- **Đổi Live Window mặc định** (chờ đo, Open Question 3).

## Decisions

### 1. Khôi phục `RemoteCache` từ lịch sử; không khôi phục `CachedFile`

Lấy lại nguyên phần ghi của `RemoteCache`:
- từ `eb9f9929^`;
- kèm `ChainSource::new`/`push`/`freeze` và `OffsetSource` (segment đọc từ sau các dòng đã rời Live Window);
- kèm 16 test của `remote_cache_test.rs`, chuyển sang `crates/log_core/tests/`.

Đây là code đã chạy và đã có test ở `remote-local-cache` (nhóm 1–4). Chỉ đổi những gì log_nsh không dùng: bỏ `append_streams`, `streams`, `set_ended`, `begin_part` nếu không ai gọi (crate có lint `unreachable_pub`).

`CachedFile` không quay lại. Nó gói model hiển thị của log_gpui (số dòng tạm, `BreakMark`, `HoldMode`, Break "previous run"). log_nsh có model riêng trong `LiveFile` (`breaks` theo vị trí, `first`, `older_left`, `earlier`, `cleared`, `loading`), và các test của Live đang dựa vào model đó. Nối `RemoteCache` thẳng vào `LiveFile` thì hành vi trên màn hình không đổi.

*Thay thế đã cân nhắc:*
- **Khôi phục `CachedFile` và cho `LiveFile` bọc nó.** Phải hoà hai cách vẽ Break và hai cách đếm dòng, và số dòng tạm không có nghĩa trong log_nsh.
- **Viết kho segment mới trong log_nsh.** Bỏ phí code đã có test.

### 2. Một chỗ nối: kho text của `LiveFile`

`LiveFile.source: Arc<BytesSource>` đổi thành một kho có hai dạng:
- `Text::Memory(Arc<BytesSource>)`: Local Live File, như bây giờ.
- `Text::Cache { cache: RemoteCache, chain: Arc<ChainSource> }`: Remote File và Remote Command.

Mọi thao tác hiện có trên text đi qua kho. Phần ghi của `Text::Cache`:

| Thao tác | `Text::Cache` làm |
|---|---|
| `push` (Tail, Append) | `append_with(lines, lens)`; segment mới thì `chain.push`; rồi `IndexedFile::extend` như bây giờ |
| `prepend` (Backfill, Earlier) | `prepend_with` (Earlier: `begin_generation` ở trên cùng), rồi index lại từ chain mới |
| `drop_oldest` (`keep_window`) | `drop_top(k)` (segment đầu đọc qua `OffsetSource` khi chỉ bỏ một phần), rồi index lại |
| `clear`, `restart` | `clear()`; index rỗng |
| `bytes_later` (Save output) | chép từng segment ra file đích (decision 9) |
| `held_bytes` | 0 (text nằm trên đĩa; kích thước cache trên đĩa có hàm riêng để hiện) |

Phần còn lại của `LiveFile` không đổi: `breaks`, `first`, `apply`, `keep_window`, `top`.

"Index lại" vẫn chạy ở chỗ `set` đang chạy (trong `pump`, trên worker), với `IndexedFile::index_now` trên chain. Chi phí bằng hôm nay (khoảng 70 ns/dòng: 7 ms cho Live Window 100.000 dòng). Khác ở chỗ byte được đọc từ page cache, thay vì chép thêm một bản trong RAM.

Độ dài byte gốc từng dòng (`bytes` của Tail/Backfill/Append) được ghi vào `seg-<k>.lens`, để biết bao nhiêu dòng nằm sau Checkpoint (decision 5) và để tính `held_start` (decision 6). Remote Command không có `bytes`; nó ghi độ dài dòng đã decode cộng 1, và không dùng đến.

*Thay thế đã cân nhắc:*
- **Trait object `dyn HeldText`.** Chỉ có hai dạng và cả hai nằm trong một module, nên enum đơn giản hơn.
- **Cho cả Local Live File vào cache.** Như vậy là chép file local sang một file local khác. Non-goal.

### 3. Thư mục: một cho mỗi lần chạy app, một cho mỗi Live Log Space

Cache nằm ở `<picker::cache_dir()>/remote-cache/run-<pid>/<space id>/<fnv64>/`:
- `fnv64` lấy trên `<device>\0<path>`, hoặc `<device>\0$<command>`;
- dùng `cache::dir_for(root = …/run-<pid>, server_id = <space id>, target)` có sẵn.

Quy tắc dọn:
- **Đóng tab cuối hoặc xoá Log Space:** `live::stop` xoá cả `<space id>/`.
- **Tắt app:** `on_app_quit` xoá `run-<pid>/`.
- **Mở app:** xoá mọi `run-*` khác bằng `cache::remove`. Hàm này bỏ qua cache mà một tiến trình khác còn giữ `lock`, nên hai app chạy cùng lúc không xoá của nhau.

Hai Live Log Space theo cùng một file có hai cache riêng. Hai tiến trình không bao giờ tranh một `lock`.

*Thay thế đã cân nhắc:*
- **Một cache cho mỗi `<device, path>`** như log_gpui. Hai Log Space mở cùng file phải chia cache và đếm số người dùng. Ngoài ra Clear hay Starting Time của một space không được đụng tới space kia.
- **Không có tầng `run-<pid>`.** Hai tiến trình đọc cùng `spaces.json` có cùng space id, nên tiến trình thứ hai bị khoá khỏi cache.

### 4. Dormant: `LiveSpace` ngủ, không bị bỏ

`live::let_go` không còn bỏ `LiveSpace` khỏi `SPACES`. Nó đặt `LiveSpace.dormant = true` và làm như sau:

- **Bỏ:**
  - mọi source (`Close`);
  - `parsed` của mỗi file (Line Index);
  - `built`, `had`;
  - các event còn trong channel;
  - `pending` (dòng chờ khi Paused).
  
  Những gì bỏ đi ở đây sẽ được đọc lại từ Checkpoint (decision 5).
- **Giữ:**
  - `RemoteCache` của mỗi file (lock vẫn giữ);
  - `breaks`, `first`, `older_left`, `earlier`, `cleared`, `window`, `errors`;
  - Checkpoint cuối;
  - `Anchored` của các Bookmark (decision 7).
  
  Mỗi file chỉ còn vài trăm byte.
- **Kết nối:** như hôm nay, giữ khi còn tab của người dùng. Agent Tab không giữ nó.

`live::reopen(w, id)` thấy `LiveSpace` đang ngủ thì làm như sau:
1. Index lại từng file từ chain của cache, trên worker, rồi build như lần đầu. Tab giữ view state (`ViewState` của `SpaceEntry`) như mọi Dormant Tab.
2. Mở source mới cho từng Remote File:
   - có Checkpoint: mở với `ResumeFrom` từ Checkpoint đó (decision 6);
   - không có Checkpoint (chưa đọc được gì): xoá cache của file và follow từ Starting Time như hôm nay.
3. Live Glob: `picker::reopen_glob` quét lại.
   - File còn khớp và đang ngủ thì được đánh thức (giữ cache).
   - File mới khớp thì join như bây giờ.
   - File Gone thì hiện từ cache và không có source.
4. `dormant = false`.

Những chỗ đang dùng `SPACES`, `shared(id)` hoặc `is_live(w, id)` với nghĩa "đang được đọc" phải coi `LiveSpace` ngủ là không đọc. Gồm: `tick`, `settle_reads`, `uses_device`, `held_bytes`, `warm::check`, `closed_live`, `info`, status bar, `mcp`. Task 3.1 rà từng chỗ.

`live::stop` (tab cuối đóng) bỏ `LiveSpace` dù đang ngủ hay không, và xoá thư mục cache của space.

*Thay thế đã cân nhắc:*
- **Giữ source Paused qua Dormant** (Dormant = Warm trừ Line Index). Cách này ít code nhất, vì không cần Resume. Nhưng mỗi Dormant Tab giữ một task và một handle SFTP mở trên Server cho từng file. Agent Tab chỉ có ở Dormant phải trả kết nối (live-tab-watch decision 6), nên vẫn cần đường Resume. Dormant nên trả mọi thứ, chỉ trừ đĩa.
- **Bản ghi riêng `Parked`** ngoài `LiveSpace`. Phải chép lại phần lớn field của `LiveFile`. Giữ `LiveSpace` và bỏ phần nặng thì ít chỗ sai hơn.

### 5. Checkpoint và các dòng sau nó

- `LiveFile::apply` ghi `SourceEvent::Checkpoint` vào cache (`set_checkpoint`, theo Generation hiện tại).
- Lúc ngủ, các dòng trong cache nằm sau `server_end` của Checkpoint cuối bị bỏ khỏi đáy cache (`drop_bottom`, đếm bằng `.lens` từ dưới lên). Đó là các dòng của tối đa 2 s cuối, chưa có Checkpoint. Source mới sẽ đọc lại chúng một lần, nên không có dòng nào lặp hay thiếu.
- `first` và `breaks` được sửa theo số dòng bị bỏ. Break nằm dưới các dòng bị bỏ được giữ ở cuối.
- Thứ tự đã đúng sẵn ở source: Checkpoint được gửi sau `read_new` (`remote.rs::new_bytes`), nên mọi `Append` mà nó tính đã tới trước.
- Một Generation mới (Break Rotated, Truncated, Replaced từ source) mở `begin_generation` trong cache. Checkpoint luôn thuộc Generation mới nhất.

*Thay thế đã cân nhắc:* source gửi Checkpoint khi bị Pause, và lúc ngủ thì lấy hết channel vào cache. Như vậy không phải đọc lại 2 s. Nhưng Space bị ẩn không được pump, và dòng chờ vì Pause của người dùng sẽ lẫn vào. Cắt theo Checkpoint đúng trong mọi trường hợp, chỉ tốn đọc lại vài giây.

### 6. Resume qua trait `Remote`

- `Remote::follow_from` có thêm tham số `resume: Option<ResumeFrom>`. Đó là đường duy nhất source được tạo; `follow` gọi nó với `start = None, resume = None`.
- `ssh.rs` đưa `resume` vào `RemoteFileSource`.
- `FakeRemote`:
  - gửi `Checkpoint` sau mỗi `Append` và `Tail`;
  - với `resume`: so offset đã giữ với file giả. Khớp thì gửi phần sau offset; file đã bị `rotate`/`truncate` trong lúc ngủ thì gửi Break.
- log_core:
  - `ResumeFrom::from_checkpoint(&cache::Checkpoint, held_start: Option<u64>)`, dùng `None` khi Checkpoint thiếu hash.
  - `held_start` là offset trên Server của dòng cũ nhất còn giữ trong Generation hiện tại, bằng `server_end − Σ lens` của Generation đó.
  - Khi resume khớp, source đặt chỗ bắt đầu đọc ngược theo `held_start` và `loaded` theo số dòng đang giữ, thay vì `usize::MAX / 2`. Nhờ vậy Load more sau khi ngủ vẫn đọc tiếp phía trên.
  - Nếu dòng cũ nhất thuộc một Generation cũ hơn (Rotated File) thì `held_start = None`, và Load more chỉ còn dẫn tới Open in full, như khi đã giữ tới đầu file.

*Thay thế đã cân nhắc:*
- **Bỏ Load more như log_gpui** (`remote-local-cache` decision 10). Load more đang có trong spec `live-log-space` của log_nsh, nên đây là Open Question 1, không quyết ở đây.

### 7. Bookmark qua Dormant

Lúc ngủ, `let_go_lines` không gọi `follow_bookmarks(.., held = false)` nữa. Nó lấy `anchor_bookmarks` (file và chỗ đứng của từng dòng), cất vào `LiveSpace`, rồi bỏ build.

Sau lần build đầu tiên khi thức dậy, `follow_bookmarks(.., held = true)` đặt Bookmark về đúng row:
- dòng còn trong cache thì vẫn "held";
- dòng đã bị cắt (decision 5, hoặc Live Window) thì thành "no longer held", như L12.

Marker không đổi so với hôm nay.

### 8. Ghi cache lỗi

Lỗi đầu tiên khi mở thư mục hoặc ghi một segment:
- dừng việc áp event của file đó;
- đóng source của nó;
- trạng thái file thành `Error`;
- notice một lần: "<file> is not read any further: could not write its Remote Cache (…)". Câu này giống `remote-local-cache` 10.5.

Các dòng đã index vẫn xem được, vì segment đã ghi vẫn đọc được. Không quay về giữ dòng trong RAM: đó sẽ là một đường code thứ hai cho cùng một loại file.

### 9. Warm Tab Budget, Save output, "N lines held"

- **Warm Tab Budget:** `warm::estimate` vẫn là số dòng × `LINE_BYTES` + `live::held_bytes`. `held_bytes` của file đi qua cache là 0, nên tab Live tính như tab Static cùng số dòng.
- **Save output:** `save_output` chép từng segment (từ sau `skip_bytes` của segment đầu) ra file đích, trên thread phụ (`marks::write_off_ui`). Không đọc cả output vào một `Vec`.
- **"N lines held":** không đổi (đếm dòng).

### 10. Đo trước khi đổi Live Window

Live Window mặc định giữ 100.000. Task 6.1 đo các số dưới đây với FakeRemote (không cần sshd), theo cách của `probe.rs`/`perf_monitor`, và ghi vào design.md này:
- RSS của một Live Log Space 1.000.000 dòng, trước và sau change;
- thời gian index lại khi cắt và khi chèn, với Live Window 100.000 và 1.000.000;
- thời gian mở lại Dormant Tab.

Đó là task 9.4 còn mở của `remote-local-cache`. Có số rồi thì người dùng quyết mặc định mới (Open Question 3).

## Số đo (2026-12-18, task 6.1)

Đo bằng test `live::held::tests::probe_remote_cache` (`#[ignore]`, chạy với `--ignored --nocapture`), một `LiveFile` nhận dòng theo lô 10.000, mỗi lô một Checkpoint. Profile test (log_nsh opt-level 1, log_core và dependency opt-level 3), không qua source thật hay GUI. RSS là của cả tiến trình test (`ps -o rss`), gồm cả bộ nhớ allocator giữ lại sau khi các lô đi qua.

| Live Window | Dòng nhận | Text | RSS tăng | Pump có cắt (TB / tệ nhất) | Ngủ | Thức (index lại) | Build đầu |
|---|---|---|---|---|---|---|---|
| 100.000 | 1.000.000 | Memory | +258 MB | 25 / 42 ms | – | – | – |
| 100.000 | 1.000.000 | Remote Cache | +41 MB | 33 / 45 ms | 1 ms | 13 ms | 1 ms |
| 1.000.000 | 2.000.000 | Memory | +365 MB | 56 / 68 ms | – | – | – |
| 1.000.000 | 2.000.000 | Remote Cache | +253 MB | 47 / 53 ms | 0 ms | 28 ms | 9 ms |

- Index lại trên UI thread khi thức dậy (28 ms với 1.010.000 dòng) đủ nhanh: không cần chuyển sang worker.
- Cắt khi vượt Live Window (index lại cả cửa sổ) dưới 70 ms ở cả hai mức.
- Với Live Window 1.000.000, RSS còn +253 MB dù text nằm trên đĩa: phần còn lại là Line Index, Arrival Times và bộ nhớ allocator giữ lại, không phải text (`held_bytes` = 0).
- Chưa đo: tiến trình app thật với source SSH (cần GUI smoke với sshd thử).

## Risks / Trade-offs

- **[Windows: xoá segment đang mở]**
  - Rủi ro: `drop_top`/`clear` xoá file segment mà `IndexedFile` cũ còn mở qua `DiskSource`. Trên Windows (Cloud PC của người dùng), xoá file đang mở có thể lỗi.
  - Cách xử lý: dựng `IndexedFile` mới trước, gọi `release()` trên chain cũ, rồi mới xoá. Segment xoá không được thì ghi vào danh sách và thử lại ở lần cắt sau và lúc ngủ.
  - Test: một test giữ handle mở khi `drop_top`.
- **[Index lại khi cắt vẫn tốn như hôm nay]**
  - Rủi ro: mỗi lần vượt `window × 1,1` thì index lại cả Live Window.
  - Cách xử lý: không tệ hơn hiện tại, và có số đo ở task 6.1. Nếu chậm (trên 100 ms với mặc định) thì làm bản cắt tại chỗ trong `LineIndex`, ở một change sau.
- **[Đĩa]**
  - Mỗi Remote File tốn tới khoảng `window × 1,1 × độ dài dòng` (100.000 × 1,1 × 125 B ≈ 14 MB), nhân với số file của mọi tab đang mở.
  - Cache chỉ sống trong phiên, và bị xoá khi đóng tab hoặc tắt app.
- **[Log nhạy cảm trên máy người dùng]**
  - Thư mục có quyền 0700, nằm dưới cache dir của app, và bị xoá khi tắt app hoặc lúc mở app.
- **[`LiveSpace` ngủ làm sai các chỗ coi `SPACES` là "đang đọc"]**
  - Task 3.1 rà mọi caller trước khi đổi `let_go`.
  - `tests/live_rule44.rs` và `tests/live_watch.rs` phải qua nguyên vẹn.
- **[FakeRemote khác source thật]**
  - Rủi ro: test headless chỉ chứng minh phần app. Đường resume thật đã được test với sshd ở `remote-local-cache` 3.2.
  - Cách xử lý: thêm một bước GUI smoke với sshd thử (`scripts/ssh-test-env.sh`), chỉ khi người dùng muốn (memory: không chạy sshd nếu không được hỏi).
- **[Hash khớp nhưng file đã khác ở giữa]**
  - Chấp nhận, như `remote-local-cache` decision 5.
- **[Tab Warm giữ lock của cache]**
  - Đúng ý: cache thuộc tab đang mở. Tiến trình khác không đụng tới, nhờ `run-<pid>`.

## Migration Plan

1. Khôi phục log_core (nhóm 1). Chưa có ai dùng, nên không đổi hành vi.
2. `Text::Cache` cho file mới follow (nhóm 2), có test so rows với `Text::Memory` trên cùng chuỗi event. Dormant vẫn như cũ.
3. Dormant ngủ và Resume (nhóm 3), vòng đời (nhóm 4).
4. Rollback: các nhóm là commit riêng. Quay lại `Text::Memory` cho Remote là đổi một dòng trong `follow_open`. Thư mục `remote-cache/` không ảnh hưởng gì nếu không dùng.

## Open Questions

1. **Load more trong log_nsh.** log_gpui đã bỏ Load more, Back to Live Window và `HoldMode::Extended` khi có cache (`remote-local-cache` decision 10), nhưng log_nsh vẫn có. Đề xuất: giữ, với `held_start` khi resume (decision 6). Bỏ Load more là một change riêng nếu người dùng muốn.
2. **CONTEXT.md, Warm Tab.** Câu "Its Remote Files are never kept: they open again from their Remote Cache" không khớp code: Warm Live Tab giữ Line Index với source Paused (live-tab-watch nhóm 0). Đề xuất: sửa CONTEXT thành "Its Remote Files keep their Line Index over their Remote Cache, their sources Paused". **Đã chốt 2026-12-18: theo đề xuất.**
3. **Live Window mặc định.** Text đã nằm trên đĩa. Có nâng mặc định từ 100.000 lên 1.000.000 như log_gpui không? Đề xuất: quyết sau khi có số đo ở task 6.1.
4. **Local Live File** vẫn giữ text trong RAM, trái quy tắc 43. Đề xuất: một ticket riêng (`devices-review/16`), đọc Line Index thẳng trên file local như Static Log Space. **Đã chốt 2026-12-18: theo đề xuất** (`.scratch/devices-review/issues/16-local-live-file-text-in-memory.md`).
5. **File Gone khi Dormant Tab mở lại.** Đề xuất: hiện lại dòng từ cache, không có source. Tab chỉ bị rời chứ chưa đóng, nên Gone vẫn "giữ dòng tới khi tab cuối đóng".
6. **Cùng một file trong hai Live Log Space** thì có hai cache, tốn đĩa gấp đôi. Đề xuất: chấp nhận (decision 3).
