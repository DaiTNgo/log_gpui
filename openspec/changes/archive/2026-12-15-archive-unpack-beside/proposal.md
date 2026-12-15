## Why

Mở một Archive hiện giải nén các entry vào archive cache của app (`<cache dir>/archive-cache/<hash>/<hash>.log`). Tên file ở đó là hash, app tự xoá chúng (Archive Cache Limit, dọn lúc khởi động, Remove Log Space), "Reveal in Finder" mở Archive gốc và "Copy path" ra đường dẫn hash. Người dùng không tìm được file đã giải nén. Quyết định đã ghi ở ADR-0028: mở Archive thì giải nén ra cạnh nó, như cách hệ điều hành vẫn làm, và các file ra là của người dùng.

## What Changes

- **BREAKING** Mở một Archive (Open Files, kéo thả, Open Folder, Recent, dòng lệnh) giải nén nó **ra cạnh nó**: `foo.zip` ra folder `foo/`, giữ tên và cây thư mục bên trong; file nén đơn `app.log.1.gz` ra `app.log.1`. Các file này là **Unpacked File**: file local bình thường, của người dùng.
- Mọi loại Archive đều theo luật này: `.zip`, `.tar`, `.tar.gz`/`.tgz`, và file nén đơn `.gz`, `.zst`, `.xz`, `.bz2`.
- Không bao giờ ghi đè: tên đã có mà không phải Unpacked File của chính Archive đó thì dùng ` (2)`. Mở lại đúng Archive đó (cùng path, size, mtime) thì dùng lại các Unpacked File, không giải nén lại.
- App **không bao giờ xoá** Unpacked File, kể cả khi Remove Log Space.
- Chỉ giải nén các entry được tick trong Open picker. Archive nằm trong Archive được giải nén thành file, không tự mở tiếp. Tên entry được làm sạch (`..`, đường dẫn tuyệt đối, ký tự và tên Windows cấm). Entry có đường dẫn vẫn quá dài thì bị bỏ qua kèm thông báo, các entry khác vẫn mở.
- Folder chứa Archive không ghi được thì giải nén vào folder `Extracted/` của app và thông báo chỗ đó. Đĩa không đủ chỗ thì từ chối kèm số liệu, không chuyển sang folder dự phòng; vẫn giữ mức chừa trống và giới hạn mỗi entry như trước.
- Mở cùng lúc một Archive và chính các Unpacked File của nó thì chỉ tính một lần.
- Static Log Space mở từ đúng một Archive được đặt tên theo Archive (`foo`). File hiện như file local, Log Name Column không còn phần `<archive> › `. Recent nhớ Archive.
- Trong lúc giải nén hiện tiến độ, xong thì báo "Unpacked to …" kèm Show in Finder.
- Menu của file: **BREAKING** bỏ "Extract this file…"; Reveal in Finder và Copy path trỏ vào Unpacked File.
- **BREAKING** Bỏ archive cache, Archive Entry và setting Archive Cache Limit. Log Space đã lưu còn Archive Entry được chuyển khi được mở: Archive được giải nén ra cạnh nó và entry thành Unpacked File; Archive đã mất thì file là "Missing". Folder `archive-cache/` cũ bị xoá khi không còn Log Space đã lưu nào chứa Archive Entry.
- Ngoài phạm vi: file nén tải từ Device (Rotated File khi Load more, Remote Copy) vẫn nằm trong folder Device copies.

## Capabilities

### New Capabilities
- `archive-unpack`: giải nén Archive ra cạnh nó: chỗ ghi và chỗ dự phòng, tên an toàn, không ghi đè, dùng lại, chỉ entry được chọn, Archive lồng nhau, dung lượng đĩa, tiến độ và thông báo, đếm một lần, chuyển Archive Entry cũ.

### Modified Capabilities
- `log-space`: nhận Archive khi mở và khi thả ra Unpacked File (tên Log Space theo Archive); loại file theo loại Log Space không còn Archive Entry; file chỉ đọc nói thêm về Unpacked File; menu của file bỏ "Extract this file…" và mục Archive Entry.
- `log-space-persistence`: danh sách file đã lưu không còn Archive Entry mới; file không còn khi mở lại thay luật archive cache bằng việc chuyển Archive Entry cũ; dọn dữ liệu app không còn archive cache và không bao giờ đụng Unpacked File.

## Impact

- `log_core`: thêm giải nén ra một folder đích với tên an toàn và không ghi đè (dựa trên `archive.rs`). `archive_cache.rs` không còn được log_nsh dùng.
- `log_nsh`: `archives.rs` (viết lại: giải nén ra cạnh Archive, sổ ghi Unpacked File, chỗ dự phòng), `state.rs` (mở và đặt tên Log Space), `picker_ui.rs` (entry được tick), `actions.rs` (bỏ Extract, Reveal và Copy path), `saved.rs` (chuyển `SourceSpec::ArchiveEntry`), `disk_sweep.rs`, `space_cleanup.rs`, `settings.rs`, `prefs.rs`, `palette_ui.rs` (bỏ Archive Cache Limit), Recent.
- Dữ liệu: thêm sổ ghi Unpacked File trong folder config. `spaces.json` cũ có `ArchiveEntry` vẫn đọc được và được chuyển dần.
- Đĩa người dùng: app giờ ghi vào folder chứa Archive.
- Tài liệu: CONTEXT.md (Archive, Unpacked File, luật 24, 25) và ADR-0028 đã cập nhật. Change cũ `add-archive-import` (đọc entry trong bộ nhớ, đường dẫn `src/` của log_gpui) đã lỗi thời so với change này.
