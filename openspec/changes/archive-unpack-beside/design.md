## Context

Hôm nay `log_nsh::archives::expand` gọi `log_core::archive_cache::unpack_all_within` để giải nén mọi entry vào `<cache dir>/archive-cache/<fnv(path,size,mtime)>/<fnv(entry)>.log`. Map `ORIGINS` (chỉ sống trong một lần chạy) nhớ file cache nào ra từ Archive nào. `saved.rs` lưu `SourceSpec::ArchiveEntry { archive, inner }`, còn `reopen` giải nén lại khi cache mất. Phần còn lại xoay quanh cache: `make_room` theo Archive Cache Limit, `disk_sweep` lúc khởi động, `space_cleanup` khi Remove Log Space, setting `archiveCache`. ADR-0028 thay tất cả bằng việc giải nén ra cạnh Archive thành Unpacked File, là file local của người dùng.

Những phần còn dùng lại được: cách đọc Archive trong `log_core::archive` (`visit_entries_counting`, `visit_all_entries_counting`, `list`, kind theo byte đầu), `copy_bounded` và `Room` (chừa 512 MB, kiểm tra trước với kích thước biết trước, kiểm tra trong lúc ghi), `Unpacking` (bộ đếm byte đã đọc và cờ huỷ), `fs_util::is_temp_name` / `TEMP_SUFFIX`, `fs_util::write_atomic`.

## Goals / Non-Goals

**Goals:**
- Một đường giải nén duy nhất trong `log_core`: Archive + folder đích + danh sách entry (hoặc tất cả) → đường dẫn từng entry, với tên an toàn và không ghi đè.
- Sổ ghi Unpacked File bền qua các lần chạy, dùng cho việc dùng lại và đếm một lần.
- Log Space chỉ thấy file local: `SourceSpec::Local` cho mọi thứ mới.
- Chuyển dần `SourceSpec::ArchiveEntry` cũ khi Log Space đó được mở.

**Non-Goals:**
- Xoá `log_core::archive_cache` khỏi crate. log_nsh thôi dùng nó; việc xoá hẳn để sau.
- Giải nén Archive trên Device, Archive có mật khẩu, `.7z`/`.rar`.
- Tự dọn Unpacked File bằng bất kỳ cách nào.

## Decisions

### D1. `log_core::unpack`: giải nén vào một folder đích
Module mới `log_core::unpack` có hàm `unpack_into(archive, kind, dest: &Dest, wanted: Option<&[&str]>, limit, &Unpacking, &Room) -> Result<Vec<(String, Result<PathBuf, ArchiveError>)>, ArchiveError>`. `Dest` là folder đích của Archive nhiều file, hoặc đường dẫn file đích của file nén đơn. Hàm dời `copy_bounded` và `Room` từ `archive_cache` sang dùng chung. Mỗi entry được ghi vào `.<tên>` + `TEMP_SUFFIX` trong đúng folder đích, rồi đổi tên khi xong. Tên bắt đầu bằng `.` và có `TEMP_SUFFIX` nên `folder_files` của Open Folder bỏ qua nó.
- *Phương án khác:* sửa `archive_cache` để nhận folder đích. Không chọn, vì module đó gắn với hash, LRU và sweep; tách riêng thì log_nsh bỏ hẳn được nó.

### D2. Không ghi đè: kiểm tra rồi đổi tên
Tên cuối của một entry được chọn bằng `free_name(path)`: nếu đã có thì thử ` (2)`, ` (3)`… chèn trước đuôi (`app.log` → `app (2).log`; `app.log.1` → `app.log (2).1`, theo quy tắc tách đuôi xoay vòng mà Log Name đang dùng). Folder gốc của Archive cũng theo luật này (`foo` → `foo (2)`), kể cả khi Archive không có đuôi, ví dụ file `data` là zip thì folder `data` trùng chính nó và thành `data (2)`. Trùng tên khác hoa thường giữa hai entry trên macOS/Windows (`App.log`, `app.log`) cũng tự ra ` (2)`. Trước khi đổi tên, app kiểm tra file đích chưa có.
- *Phương án khác:* `hard_link` rồi xoá `.part` (nguyên tử, báo lỗi nếu đã có). Không chọn, vì hard link không chạy trên exFAT/FAT của ổ USB. Kẽ hở giữa kiểm tra và đổi tên chỉ vài micro giây.

### D3. Tên entry an toàn
Hàm `safe_rel_path(entry, platform) -> Option<PathBuf>` bỏ các phần `..`, `.`, gốc `/`, `C:\` và `\\server\`. Với `Platform::Windows`, hàm thay `<>:"|?*` và ký tự điều khiển bằng `_`, thêm `_` vào tên dành riêng, bỏ dấu chấm và dấu cách ở cuối từng phần. Kết quả rỗng nghĩa là entry bị bỏ qua. `platform` là tham số để test được cả hai nền tảng trên một máy. Rust std tự dùng đường dẫn `\\?\` khi vượt `MAX_PATH`, nên trên NTFS "quá dài" thực tế chỉ xảy ra với lỗi của hệ thống file. Lỗi đó thành `Err` cho riêng entry đó, không làm hỏng cả lần giải nén.

### D4. Chọn folder đích và chỗ dự phòng
`dest_for(archive)` mặc định chọn folder chứa Archive. Nếu tạo folder gốc (hoặc file `.part` đầu tiên) báo `PermissionDenied` hoặc `ReadOnlyFilesystem`, app thử lại một lần với `<cache_dir>/Extracted/`. Dùng `cache_dir` vì trên Windows nó nằm dưới `%LOCALAPPDATA%`, không theo roaming profile (disk-writes/07). Lỗi `StorageFull`, hay `Room` từ chối, **không** chuyển sang dự phòng.

### D5. Sổ ghi Unpacked File
File `unpacked.tsv` trong `config_dir`, ghi bằng `write_atomic`. Mỗi dòng gồm: đường dẫn Archive (đã canonical), size, mtime (ns), folder hoặc file đích, rồi các cặp `entry → đường dẫn tương đối`. Cách dùng:
- **Dùng lại:** khoá (path, size, mtime) khớp thì với mỗi entry cần, file còn trên đĩa sẽ được dùng, file đã mất sẽ được giải nén lại vào đúng đường dẫn cũ. Nếu chỗ đó đã bị người dùng đặt file khác vào thì dùng ` (2)`.
- **Đếm một lần:** khi mở một tập đường dẫn, các Archive trong tập cho ra tập Unpacked File theo sổ ghi; file local nào trùng tập đó bị bỏ khỏi danh sách trước khi tạo Log Space. Khi Add files vào Log Space đã có, luật "file đã có" sẵn có lo phần còn lại.
- Dòng của Archive không còn trên đĩa được bỏ khi ghi sổ lần sau. Sổ ghi chỉ là gợi ý: mất sổ thì lần mở sau giải nén ra ` (2)`, không hỏng gì.
- *Phương án khác:* file ẩn `.log_nsh` trong `foo/`. Không chọn, vì không áp dụng được cho file nén đơn và để rác trong folder của người dùng.

### D6. Mở và đặt tên Log Space
`archives::expand` trả về đường dẫn local và tên, không còn `ORIGINS`. `saved::SourceSpec::from_path` luôn ra `Local`. `state.rs` (chỗ gọi `expand`) đặt tên Log Space theo Archive bỏ đuôi khi tập mở là đúng một Archive. `picker_ui.rs` truyền danh sách entry được tick vào `wanted`. Open picker vẫn liệt kê entry bằng `archive::list` như cũ. Recent lưu đường dẫn đã chọn, tức là Archive.

### D7. Tiến độ và thông báo
`Unpacking.read` đếm byte đã đọc của Archive. Status bar hiện "Unpacking <tên>…" kèm phần trăm theo kích thước Archive. Khi xong mà có ghi ít nhất một file, hiện "Unpacked to <folder>" kèm nút Show in Finder qua `reveal_path`. Khi phải dùng chỗ dự phòng, thông báo thêm lý do. Entry bị bỏ qua được liệt kê trong cùng thông báo.

### D8. Chuyển Archive Entry cũ
`SourceSpec::ArchiveEntry` vẫn deserialize được. Khi Log Space được mở (`saved.rs`, chỗ đang gọi `reopen`), app gọi giải nén ra cạnh Archive với `wanted = [inner]`, thay source bằng `Local(path)` và đánh dấu Log Space cần lưu. Nếu Archive đã mất thì file là Missing với đường dẫn hiển thị cũ, kèm Locate…. `disk_sweep` khi khởi động: nếu `spaces.json` đọc được và không còn `ArchiveEntry` nào thì xoá `<cache_dir>/archive-cache/`. Ngoài ra `disk_sweep` không đụng vào gì liên quan tới Archive.

### D9. Gỡ các phần của cache
Bỏ `archives::{install, set_cache_limit_gb, CACHE_LIMIT, READ, unpack_kept*, unpack_all_kept*, cache_size, cache_root, origin, unpacked, reopen, forget, extract}`. Bỏ nhánh `ArchiveEntry` trong `space_cleanup`, chỉ giữ cho dữ liệu cũ những gì D8 cần. Bỏ `archiveCache` khỏi `prefs.rs`, `palette_ui.rs` và `settings.rs`: key cũ trong file prefs bị bỏ qua. Bỏ "Extract this file…" trong `actions.rs`. Reveal và Copy path dùng `f.path`, giờ chính là Unpacked File. `FileKey::Entry` trong `state.rs` chỉ còn dùng cho dữ liệu cũ.

## Risks / Trade-offs

- [Ghi vào folder của người dùng có thể chậm (ổ mạng) hoặc bị antivirus khoá file vừa tạo] → Đổi tên có retry ngắn trên Windows. Tiến độ cho người dùng thấy app đang làm gì.
- [App bị kill giữa chừng để lại `.<tên>…part` trong folder của người dùng] → File đó ẩn và Open Folder bỏ qua. Lần giải nén sau của cùng Archive vào cùng folder sẽ xoá các `.part` *mà app tự đặt tên* trong folder đó. Đây là file tạm của app, không phải Unpacked File.
- [Đĩa của người dùng đầy dần vì app không dọn] → Đây là đánh đổi đã chấp nhận ở ADR-0028. Thông báo "Unpacked to …" cho biết rõ chỗ để tự dọn.
- [Sổ ghi lệch với đĩa (người dùng đổi tên `foo/`, chép zip sang chỗ khác)] → Sổ chỉ là gợi ý; lệch thì giải nén lại theo luật không ghi đè, không bao giờ ghi đè hay xoá.
- [Trùng tên do chuẩn hoá Unicode (NFD trên macOS)] → Kiểm tra tồn tại bằng hệ thống file, không so chuỗi, nên trùng sẽ ra ` (2)`.
- [Log Space cũ có rất nhiều Archive Entry, mở lần đầu sau nâng cấp sẽ chậm] → Chỉ xảy ra một lần cho mỗi Log Space, có tiến độ.

## Migration Plan

1. Phát hành bản đọc được cả `ArchiveEntry` lẫn `Local`. Log Space mới chỉ lưu `Local`.
2. Mỗi Log Space cũ được chuyển khi mở (D8). `archive-cache/` bị xoá ở lần khởi động đầu tiên mà không còn `ArchiveEntry` nào.
3. Quay lại bản cũ: `spaces.json` đã chuyển chỉ còn `Local` trỏ vào Unpacked File, bản cũ vẫn đọc được như file local. Không cần rollback dữ liệu.

## Open Questions

- Có xoá hẳn `log_core::archive_cache` (và test của nó) trong change này không, hay để một ticket riêng? Mặc định là để ticket riêng.
