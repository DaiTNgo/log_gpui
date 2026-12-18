Build: không chạy `cargo build`/`check`/`run` (AGENTS.md). Mỗi nhóm chỉ chạy test của phần đã đổi, `rtk proxy cargo test -p <crate> --test <name> --no-fail-fast`. Không chạy sshd nếu người dùng không yêu cầu.

## 1. log_core: khôi phục Remote Cache (decision 1)

- [x] 1.1 `crates/log_core/src/remote/cache.rs`: lấy lại `RemoteCache` từ `git show eb9f9929^:crates/log_core/src/remote/cache.rs`, bỏ `#[cfg(test)]`.
  - Gồm: `open(dir, server_id, target, segment_lines)`, `meta`, `lines`, `segment_paths`, `chain`, `save`, `begin_generation`, `add_earlier_generation_with`, `append_with`, `prepend_with`, `lens_of`, `drop_top`, `drop_bottom`, `trim_to`, `clear`, `set_checkpoint`, `has_lines`.
  - Không lấy lại những gì log_nsh không gọi (`append_streams`, `streams`, `set_ended`, `begin_part`, `stream_code`). Lint `unreachable_pub` phải sạch.
  - Giữ `try_lock_briefly`, `remove`, `list`, `sweep` hiện có.
- [x] 1.2 `crates/log_core/src/index/source.rs`: lấy lại `ChainSource::new`, `push`, `freeze`, `generations` và `OffsetSource::new` từ `eb9f9929^`, chỉ phần `RemoteCache::chain` cần.
- [x] 1.3 Test `crates/log_core/tests/remote_cache_test.rs`, chuyển từ `dc1a5fb8^:crates/log_gpui/tests/remote_cache_test.rs` (đổi `log_gpui::` thành `log_core::`, bỏ test của phần không lấy lại).
  - Thêm test: `drop_top` trong khi một `DiskSource` còn mở segment đó. Segment không xoá được thì được xoá ở lần sau, và dòng đọc ra vẫn đúng (rủi ro Windows).
  - Chạy: `cargo test -p log_core --test remote_cache_test`, và unit test `remote::cache`.
- [x] 1.4 `crates/log_core/src/live/remote.rs`: `ResumeFrom::from_checkpoint(&cache::Checkpoint, held_start: Option<u64>) -> Option<ResumeFrom>`, trả `None` khi thiếu hash (decision 6).
  - Khi resume khớp:
    - `held_start` có: đọc ngược bắt đầu từ `held_start`, `loaded` là số dòng đang giữ, để Load more (`SetWindow`) đọc tiếp phía trên;
    - `held_start` không có: giữ `loaded = usize::MAX / 2` như bây giờ.
  - Test: unit test cho `from_checkpoint`. Phần đọc ngược thật chỉ kiểm được với sshd; ghi lại là chưa chạy nếu người dùng không yêu cầu.

## 2. log_nsh: dòng Remote đi qua Remote Cache (decisions 2, 3, 5, 8)

- [x] 2.1 `crates/log_nsh/src/live/held.rs`: `LiveFile.source` thành `enum Text { Memory(Arc<BytesSource>), Cache { cache: RemoteCache, chain: Arc<ChainSource> } }`.
  - `push`, `set`, `prepend`, `drop_oldest`, `restart`, `clear`, `bytes`, `bytes_later` và `held_bytes` đi qua nó, như bảng ở decision 2.
  - `Text::Memory` giữ nguyên code hiện tại.
- [x] 2.2 Thư mục cache (decision 3):
  - `live::cache_root()` = `log_core::remote::cache::root_in(&picker::cache_dir()).join(format!("run-{}", std::process::id()))`.
    - *Làm:* cửa sổ thứ hai của cùng tiến trình (mỗi app headless của test chạy song song) dùng `run-<pid>.<n>`, để hai app trong một tiến trình không tranh `lock` của cùng `<space id>`.
  - `follow_open` mở `RemoteCache` ở `dir_for(root, <space id>, target)` cho mỗi file không phải `LOCAL_DEVICE`, với `segment_lines = max(window / 10, 1)`.
  - Mở lỗi: áp decision 8 (2.5).
- [x] 2.3 `LiveFile::apply`:
  - Tail, Append, Backfill và Earlier ghi `bytes` vào `.lens`. Remote Command không có `bytes` nên ghi `len + 1`.
  - Earlier mở `begin_generation` ở trên cùng.
  - Break bắt đầu Generation mới (`starts_generation`) mở `begin_generation` ở dưới.
  - `SourceEvent::Checkpoint` gọi `set_checkpoint`.
- [x] 2.4 Sau `drop_top`, `prepend` hoặc `clear`: dựng `IndexedFile` mới trên chain mới, gọi `release()` trên chain cũ, rồi mới xoá segment (rủi ro Windows).
- [x] 2.5 Ghi lỗi (decision 8):
  - lỗi đầu tiên dừng việc áp event của file, gửi `Close`, đặt `status = Error(..)`;
  - notice một lần "<file> is not read any further: could not write its Remote Cache (…)";
  - event đến sau bị bỏ; dòng đã có vẫn hiện.
- [x] 2.6 Test (unit trong `held.rs`, với `fake(window)` đã có):
  - **Cùng rows.** Cùng chuỗi event (Tail, Append, Backfill, Earlier, Break, cắt Live Window, Clear, Load more) cho `Text::Memory` và `Text::Cache` ra cùng rows, Break, `first` và `top()`.
  - **Text ra khỏi RAM.** `held_bytes() == 0` với cache.
  - **Ghi lỗi.** Thư mục chỉ đọc thì có notice, source nhận `Close`, rows còn.
  - Chạy: `cargo test -p log_nsh --lib live::held`.

## 3. Dormant mở lại từ Remote Cache (decisions 4, 5, 6, 7)

- [x] 3.1 Rà mọi chỗ dùng `SPACES`, `shared(id)`, `read_space`, `is_live`, `closed_live`, `held_bytes`, `uses_device`, `settle_reads`, `tick`, `warm::check`, `live::info`, `mcp`.
  - Ghi vào ghi chú cuối file này chỗ nào phải coi `LiveSpace.dormant` là "không đọc".
  - Chưa đổi hành vi.
- [x] 3.2 `LiveSpace.dormant` và `LiveSpace::sleep()`:
  - đóng source, bỏ channel và `pending`;
  - `drop_bottom` các dòng sau `server_end` của Checkpoint cuối (đếm bằng `.lens`), rồi sửa `first` và `breaks`;
  - bỏ `parsed`, `built` và `had`.
  
  `live::let_go` gọi `sleep()` thay vì bỏ `LiveSpace` khỏi `SPACES`, và vẫn trả kết nối như hiện nay.
- [x] 3.3 Bookmark (decision 7):
  - `let_go_lines` cất `anchor_bookmarks` vào `LiveSpace` thay vì `follow_bookmarks(.., false)`;
  - sau build đầu khi thức dậy, gọi `follow_bookmarks(.., true)`.
- [x] 3.4 `device/remote.rs`: `Remote::follow_from(d, what, window, start, resume: Option<ResumeFrom>)`.
  - Sửa `device/ssh.rs` (đưa vào `RemoteFileSource.resume`), `device/fake.rs` và mọi caller.
- [x] 3.5 `device/fake.rs`:
  - gửi `Checkpoint` sau mỗi Tail và Append (offset theo byte của file giả, hash là `fnv64` của file giả);
  - với `resume`: khớp thì gửi phần sau `server_end`; file đã `rotate` hoặc bị `truncate` thì gửi Break Rotated hoặc Truncated, rồi Tail của file mới.
- [x] 3.6 `live::reopen` với `LiveSpace` đang ngủ:
  - index từng file từ chain trên worker, rồi build;
  - source mới với `ResumeFrom::from_checkpoint` (`held_start` = `server_end − Σ lens` của Generation hiện tại);
  - file không có Checkpoint: `clear` cache rồi follow từ Starting Time;
  - `dormant = false`.
- [x] 3.7 Live Glob: `picker::reopen_glob` với `LiveSpace` đang ngủ.
  - File còn khớp: đánh thức file đó, theo 3.6.
  - File mới khớp: join như hiện nay.
  - File Gone: hiện từ cache, không có source (Open Question 5).
- [x] 3.8 Test headless `crates/log_nsh/tests/live_rule44.rs` (thêm bước, FakeRemote, Warm Tab Budget 0 để rời là Dormant):
  - **Ghi thêm khi Dormant.** Rời tab, file giả được ghi thêm, chọn lại tab: mọi dòng có đúng một lần, dòng cũ hiện trước khi source mới gửi gì, và source mới chỉ gửi phần sau Checkpoint (không Tail lại).
  - **Starting Time.** File có Starting Time thì không bị đọc lại từ Starting Time.
  - **Rotate khi Dormant.** Có Break "rotated", dòng cũ ở trên, dòng file mới ở dưới.
  - **Không có Checkpoint.** Đọc từ Starting Time như hiện nay.
  - **Bookmark.** Bookmark trên một dòng còn trong cache vẫn held sau khi mở lại.
  - **Load more sau khi mở lại.** Đọc tiếp phía trên.
  - **Live Glob.** File Gone vẫn hiện từ cache.
  - Chạy: `cargo test -p log_nsh --test live_rule44 --test live_watch --test live_bookmarks --test live --no-fail-fast`.

## 4. Vòng đời của Remote Cache (decision 3)

- [x] 4.1 `live::stop` (tab cuối đóng, Log Space bị xoá): xoá `<run>/<space id>/` sau khi `LiveSpace` và các `RemoteCache` của nó đã đóng.
- [x] 4.2 `LiveSpace::remove` và `regroup` (file rời Log Space, Live Glob thu hẹp) và `swap` (Edit… thành path hoặc Device khác): đóng `RemoteCache` của file cũ rồi `cache::remove` thư mục của nó.
  - `reread` (Edit… chỉ đổi Starting Time): `clear` cache.
  - Undo của Remove Log Space follow lại từ đầu, như hiện nay.
- [x] 4.3 `on_app_quit` (`nsh_core::element::desktop`): xoá `run-<pid>/`.
  - Lúc mở app, trước khi tab đầu được đọc: xoá mọi `remote-cache/run-*` khác bằng `cache::remove` (bỏ qua cache mà tiến trình khác còn giữ lock), rồi xoá thư mục `run-*` rỗng.
  - Đặt cạnh `disk_sweep::start` (`saved.rs`).
- [x] 4.4 Test:
  - `tests/live_edit.rs`: đổi path thì thư mục cache cũ mất; đổi Starting Time thì cache rỗng rồi có dòng mới.
  - `tests/remove_space.rs`: xoá Log Space thì thư mục space mất.
  - `tests/cache_folder.rs`: một `remote-cache/run-1/…` còn sót bị xoá lúc mở; cache nằm dưới cache dir, không nằm dưới config dir.
  - `live_rule44`: đóng tab cuối thì thư mục space mất; rời tab (Warm và Dormant) thì thư mục còn.

## 5. Warm Tab Budget và Save output (decision 9)

- [x] 5.1 `warm.rs`: sửa doc comment (text của Live nằm trên đĩa; `held_bytes` chỉ còn Local Live File).
  - Test trong `live_rule44` hoặc `live_watch`: một tab Live 100.000 dòng có `estimate` bằng số dòng × `LINE_BYTES`.
- [x] 5.2 `live::save_output`: chép từng segment ra file đích trên `marks::write_off_ui`, segment đầu từ sau `skip_bytes`.
  - `Text::Memory` giữ đường cũ.
  - Test: `tests/live_save_output.rs` ra cùng nội dung, kể cả sau khi Live Window đã cắt.

## 6. Đo, tài liệu, kiểm cuối

- [x] 6.1 Đo theo decision 10 (FakeRemote, release build của test probe nếu có sẵn; không `cargo build` riêng):
  - RSS của Live Log Space 1.000.000 dòng, trước (`Text::Memory`) và sau;
  - thời gian index lại khi cắt và khi chèn, với Live Window 100.000 và 1.000.000;
  - thời gian mở lại Dormant Tab.
  
  Ghi vào design.md mục "Số đo". Đánh dấu task 9.4 của `openspec/changes/remote-local-cache/tasks.md` là được thay bằng task này.
- [x] 6.2 `CONTEXT.md`, sau khi người dùng trả lời Open Questions 2 và 4:
  - Warm Tab (Remote File giữ Line Index trên Remote Cache, source Paused);
  - quy tắc 43 (nói rõ Local Live File còn giữ dòng trong memory nếu Open Question 4 thành ticket riêng);
  - Remote Cache (thư mục theo lần chạy và theo Log Space nếu cần nói).
- [x] 6.3 Ghi chú cuối `openspec/changes/live-tab-watch/tasks.md`: dòng "log_nsh chưa có Remote Cache" trỏ tới change này.
  - Ticket `.scratch/devices-review/issues/15`: Status và Comment.
- [x] 6.4 Chạy lại các test Live liên quan một lượt: `live`, `live_rule44`, `live_watch`, `live_edit`, `live_bookmarks`, `live_rotated_files`, `live_save_output`, `live_starting_time`, `spaces_sidebar_live_batch`, `remove_space`, `cache_folder`, `remote_cache_test`.
  - GUI smoke với sshd thử (rời tab, ghi thêm, quay lại) chỉ khi người dùng yêu cầu.

## Ghi chú khi làm (2026-12-18)

**3.1 Rà chỗ coi `SPACES` là "đang đọc".** `LiveSpace.dormant` (ngủ) vẫn nằm trong `SPACES`, nhưng `w.live.info` của nó bị bỏ, nên mọi chỗ dựa vào `is_live`/`closed_live`/`info` đã coi nó là không đọc:
- `is_live`, `closed_live`, `uses_device`, `warm::check`/`estimate`, `live::info`, status bar, `mcp` (`groups.rs`, `target.rs`), `picker` (Live Glob rescans, đều chặn bằng `is_live`), `call::is_dormant`: không phải đổi.
- `held_bytes`: file đi qua cache trả 0; space ngủ không nằm trong Warm nên không được tính.
- Phải đổi: `settle_reads` (bỏ qua space ngủ, không `wake`/`hide`/`tick_space`), `LiveSpace::pump`/`plan` (space ngủ không pump, không build), `take_in` (build làm xong sau khi space ngủ thì bỏ), `follow_open`/`browser::start_sources` vào một space ngủ (`reopen` đánh thức trước, nên `follows()` bỏ qua file đã có), `stop`/`let_go_lines` (dùng Bookmark đã cất lúc ngủ, xoá thư mục cache).
- `tick` (space không còn tab thì `stop`) và `browser::sync_last_urls` đúng cả với space ngủ.

**Quyết định khi làm (cần người dùng xem):**
- **Space có file giữ text trong RAM không ngủ.** `LiveSpace::can_sleep()` chỉ đúng khi mọi file đi qua Remote Cache. Space có Local Live File, Browser Console hoặc Logcat thành Dormant như cũ (bỏ hết, follow lại khi chọn lại), và thư mục cache của các Remote File trong nó bị xoá. Design không nói tới trường hợp này.
- **Dòng sau Checkpoint đếm bằng một bộ đếm** (`since_checkpoint`: dòng Tail/Append từ Checkpoint cuối), không bằng `.lens`: `server_end` không cho biết dòng cuối đang giữ kết thúc ở đâu. Generation mới chưa có Checkpoint thì không resume được: cache bị xoá và file đọc lại từ Starting Time.
- **Index lại khi thức dậy chạy trên UI thread** (`live::wake_space` rồi `tick_space(first)`), không trên worker như design: đơn giản hơn và dòng hiện ngay. Số đo 6.1: 28 ms với 1.010.000 dòng, nên giữ trên UI thread.
- **Test 3.8 nằm ở binary riêng** `tests/live_dormant_cache.rs` (Warm Tab Budget 0 là setting của cả tiến trình; `live_rule44` cần Warm). Phần 4.4 cho `live_edit`/`remove_space` là unit test trong `held.rs` (`a_file_leaving_its_log_space_takes_its_remote_cache_with_it`); `stop` được kiểm bằng đóng tab cuối trong `live_dormant_cache`.
- **Chưa có test:** "Không có Checkpoint" và "Starting Time không áp lại" ở GUI (FakeRemote luôn gửi Checkpoint; `fake.starts` không đổi khi resume đã cho thấy không follow lại từ Starting Time), và Live Glob có file Gone khi thức dậy.
- **Load more sau khi cửa sổ bị cắt** (đọc code, chưa kiểm bằng test): source đếm cả các dòng app đã bỏ ở `keep_window`, nên Load more có vẻ đọc phía trên dòng cũ nhất *source* đã gửi và để lại một khoảng trống. FakeRemote làm vậy; với source thật có thể đã có từ trước change này. Test 3.8 tránh trường hợp này.

- **3.7 Live Glob** đi qua `wake_space` (gọi đầu `reopen`, trước `reopen_glob`): file đã có được đánh thức và resume, `followed_files_on` thấy chúng nên `reopen_glob` chỉ join file mới khớp. File Gone giữ dòng từ cache; source mới của nó báo lỗi như hiện nay. Chưa có test.
- **5.1** chỉ sửa doc comment; chưa có test `estimate` cho tab 100.000 dòng.
- **Kiểm 2026-12-18:** `live_watch` đổi: chọn lại tab Dormant giờ resume từ Checkpoint (`starts` không tăng, `fake.resumed` có file). `tests/live.rs` hỏng ở menu Log Format (có thêm "OTLP JSON Lines" từ change otel-viewer-tab), không liên quan tới change này.
- **6.2** (2026-12-18): người dùng chọn đề xuất của Open Questions 2 và 4. CONTEXT.md sửa Warm Tab, Remote Cache (lúc nào xoá), Dormant Tab (space có Local Live File, Browser Console, Logcat) và quy tắc 43; ticket `devices-review/16` cho Local Live File.
- **Thử app thật với sshd thử (2026-12-18, người dùng yêu cầu).** App chạy với config riêng (Device SSH tới `127.0.0.1:2244`, Warm Tab Budget 0, Live Window 50), điều khiển qua MCP Server (`run_command`, `read_rows` trên tab của người dùng). Đúng: tab rời thì Dormant ("its lines stay in its Remote Caches"), chọn lại thì dòng hiện ngay từ cache và 7 dòng ghi thêm lúc Dormant được đọc đúng một lần; Load more sau khi thức đọc phía trên dòng cũ nhất (`held_start`); thư mục `run-<pid>` của lần chạy bị Ctrl-C bị xoá lúc mở lại. **Sửa:** file bị rotate lúc Dormant: source SSH thật thấy file mới nhưng đọc nó từ cuối (như lần mở đầu), nên các dòng file mới đã có bị bỏ. Giờ `resume` gọi `new_generation` và đọc file mới từ byte đầu, như khi rotate lúc đang theo (`crates/log_core/src/live/remote.rs`). Chưa có test tự động cho nhánh này (vòng đọc SFTP không có test không cần sshd).
- Ghi chú: Remote File không có Starting Time mở lần đầu từ cuối file và không đọc dòng cũ cho tới Load more (từ `eede1529`, không do change này); FakeRemote thì gửi luôn các dòng mới nhất.
