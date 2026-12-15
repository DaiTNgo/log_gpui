## 1. log_core: giải nén vào một folder đích

- [x] 1.1 Tạo `log_core::unpack`. Dời `copy_bounded`, `Room` và `Unpacking` từ `archive_cache` sang dùng chung, cho `archive_cache` dùng lại chúng mà không đổi hành vi
- [x] 1.2 Viết `safe_rel_path(entry, platform)`: bỏ `..`, `.`, gốc tuyệt đối; với Windows thay `<>:"|?*` và ký tự điều khiển bằng `_`, thêm `_` vào tên dành riêng, bỏ dấu chấm và dấu cách ở cuối; tên rỗng thì trả `None`. Unit test cho zip-slip, `C:\`, `12:00.log`, `CON.log`
- [x] 1.3 Viết `free_name(path)`: chèn ` (2)`, ` (3)`… trước đuôi theo quy tắc tách đuôi xoay vòng của Log Name (`app.log` → `app (2).log`, `app.log.1` → `app.log (2).1`, folder `foo` → `foo (2)`). Unit test cho các trường hợp đó và cho file không đuôi
- [x] 1.4 Viết `unpack_into(archive, kind, dest, wanted, limit, &Unpacking, &Room)`: ghi `.<tên>` + `TEMP_SUFFIX` vào folder đích, kiểm tra chưa có rồi mới đổi tên, mỗi entry lỗi riêng. Bỏ `__MACOSX/` và `.DS_Store`. Archive lồng bên trong được ghi ra như một file
- [x] 1.5 Unit test `unpack_into`: zip giữ cây thư mục; `.gz` ra một file; không ghi đè một file có sẵn; `wanted` chỉ ghi entry được chọn; `Room` từ chối trước khi ghi và không để lại file nào; huỷ giữa chừng không để lại `.part`

## 2. Folder đích và chỗ dự phòng

- [x] 2.1 Viết `dest_for(archive, cache_dir)`: folder chứa Archive, tên folder hoặc file theo Archive bỏ đuôi, qua `free_name`. Khi gặp `PermissionDenied` hoặc `ReadOnlyFilesystem` thì chuyển sang `<cache_dir>/Extracted/`; `StorageFull` không chuyển
- [x] 2.2 Test: folder chỉ đọc thì ra `Extracted/`; đĩa không đủ chỗ thì báo lỗi kèm số liệu và không ra `Extracted/`; Archive không đuôi thì ra `data (2)/`

## 3. Sổ ghi Unpacked File

- [x] 3.1 Thêm `unpacked.tsv` trong `config_dir` (đọc, ghi bằng `write_atomic`): khoá theo path, size, mtime của Archive, lưu đích và các cặp `entry → đường dẫn tương đối`; bỏ các dòng của Archive không còn
- [x] 3.2 Dùng lại: Archive chưa đổi thì lấy các file còn trên đĩa và chỉ giải nén các entry thiếu vào đúng chỗ cũ; Archive đã đổi thì giải nén ra một đích mới qua `free_name`
- [x] 3.3 Đếm một lần: khi mở một tập đường dẫn, bỏ các file local trùng với Unpacked File của Archive cùng có trong tập
- [x] 3.4 Test: mở lại thì không giải nén lại; xoá một Unpacked File thì chỉ file đó được giải nén lại; zip đổi thì ra `bundle (2)/`; Open Folder có cả `app.log.1.gz` lẫn `app.log.1` thì mỗi file có một lần; mất sổ thì ra ` (2)`, không ghi đè

## 4. Luồng mở trong log_nsh

- [x] 4.1 Viết lại `archives::expand` và `unpack_entries` trên `unpack_into`, `dest_for` và sổ ghi; trả về đường dẫn local; bỏ `ORIGINS`
- [x] 4.2 `saved::SourceSpec::from_path` luôn trả `Local` cho file mới
- [x] 4.3 `state.rs`: Static Log Space mở từ đúng một Archive được đặt tên theo Archive bỏ đuôi (`bundle.zip` → "bundle", `logs.tar.gz` → "logs")
- [x] 4.4 `picker_ui.rs`: truyền các entry được tick vào `wanted`; Recent lưu Archive
- [x] 4.5 Status bar: "Unpacking <tên>…" kèm tiến độ từ `Unpacking.read`; "Unpacked to <folder>" kèm Show in Finder khi có ghi file; nêu lý do khi dùng chỗ dự phòng và liệt kê entry bị bỏ qua; không hiện gì khi chỉ dùng lại
- [x] 4.6 Test UI (`crates/log_nsh/tests`): thả `bundle.zip` thì có `bundle/…` trên đĩa và Log Space "bundle"; mở lại từ Recent thì không có `bundle (2)/`; tick một entry thì chỉ entry đó có trên đĩa; zip chứa `day1.tar.gz` thì nó không được mở

## 5. Menu của file

- [x] 5.1 `actions.rs`: bỏ "Extract this file…"; Reveal in Finder và Copy path của Unpacked File dùng chính đường dẫn của nó
- [x] 5.2 Test menu: Unpacked File có Open in new Log Space, Reveal in Finder, Copy path, Log Format, Rename…, Remove from Log Space, không có Extract; Copy path chép `…/bundle/var/log/app.log`

## 6. Chuyển dữ liệu cũ

- [x] 6.1 `saved.rs`: khi mở một Log Space có `SourceSpec::ArchiveEntry`, giải nén entry đó ra cạnh Archive, thay bằng `Local` và lưu lại; Archive mất thì file là Missing kèm Locate…
- [x] 6.2 `disk_sweep.rs`: khi `spaces.json` đọc được và không còn `ArchiveEntry` nào thì xoá `<cache_dir>/archive-cache/`, ngoài ra không xoá gì liên quan tới Archive
- [x] 6.3 Test: Log Space cũ với Archive còn thì được chuyển thành Unpacked File; Archive mất thì Missing; `archive-cache/` chỉ bị xoá khi hết `ArchiveEntry`; `spaces.json` không đọc được thì không xoá gì

## 7. Gỡ archive cache

- [x] 7.1 Bỏ phần cache trong `archives.rs` (`install`, `CACHE_LIMIT`, `READ`, `unpack_kept*`, `unpack_all_kept*`, `cache_size`, `cache_root`, `origin`, `unpacked`, `reopen`, `forget`, `extract`) và lời gọi `archives::install` trong `lib.rs`
- [x] 7.2 `space_cleanup.rs`: bỏ nhánh `ArchiveEntry`; Remove Log Space không bao giờ xoá Unpacked File, kể cả trong `Extracted/`
- [x] 7.3 Bỏ setting `archiveCache` khỏi `prefs.rs`, `palette_ui.rs` và `settings.rs` (cả dòng hiện dung lượng); key cũ trong file prefs bị bỏ qua; cập nhật `tests/settings.rs`
- [x] 7.4 Test: Remove Log Space mở từ Archive thì folder đã giải nén vẫn còn sau khi thông báo Undo đóng

## 8. Tài liệu và kiểm tra

- [x] 8.1 Sửa Purpose của `openspec/specs/static-log-space/spec.md`, bỏ chữ "Archive Entry"
- [x] 8.2 Chạy các test liên quan tới phần đã đổi (unit test của `log_core::unpack`, `archives`, `saved`, `disk_sweep`, `space_cleanup`, và các file `crates/log_nsh/tests` của open, menu, settings), không chạy `cargo build` hay cả bộ test
- [ ] 8.3 Thử trong app: mở một zip trong `~/Downloads`, Show in Finder, Copy path, mở lại từ Recent, Remove Log Space rồi kiểm tra folder vẫn còn
