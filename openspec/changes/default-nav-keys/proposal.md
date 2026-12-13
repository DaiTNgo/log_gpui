## Why

Khi đọc log, người dùng nhảy liên tục: tới lỗi kế tiếp, bookmark kế tiếp, chỗ file bị rotate hay mất kết nối. Next/Prev Error đã có phím (⌘E / ⌘⇧E), nhưng Next/Prev Bookmark và Next/Prev Break chưa có phím mặc định (`keymap.rs`: "no pair has proved itself yet"), còn Next Warning chỉ chạy được bằng cách bấm số warning trên status bar và không có Previous. Nghiên cứu (`docs/research/log-debugging-user-behavior.md`) xếp di chuyển bằng một phím vào năm khoảng trống chính; lnav dùng `u`/`U` cho bookmark và `w`/`W` cho warning từ lâu. Người dùng đồng ý ý này ngày 2026-12-13.

## What Changes

- Gán Shortcut mặc định: Next/Previous Bookmark `u` / `⇧U`; Next/Previous Break `r` / `⇧R`.
- Thêm hai Command "Navigate: Next Warning" và "Navigate: Previous Warning" với `w` / `⇧W`; số warning trên status bar chạy Next Warning như hiện nay.
- Các phím một chữ chỉ chạy khi bàn phím ở Main View hoặc Bottom View, như `M`, `H`, `B` hiện có; gõ chữ trong ô nhập không bị ảnh hưởng.
- Người dùng vẫn đổi được mọi phím ở trang Keymap.

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `view-navigation`: Bookmark và Break có Shortcut mặc định; thêm Next/Previous Warning.

## Impact

- `crates/log_core/src/keymap.rs`: Command `GoNextWarning`, `GoPrevWarning`; Shortcut mặc định cho Bookmark, Break, Warning; bỏ chú thích "no pair has proved itself yet".
- `crates/log_nsh/src/palette_ui.rs`: `jump_marked` cho cả hai hướng với WARN_MARK, báo "No warning after/before this line".
- Nơi đăng ký phím một chữ (`more_cmds.rs`) để `u`, `w`, `r` theo cùng quy tắc với `m`, `h`, `b`.
- Người dùng đã tự gán `u`, `w` hay `r` cho Command khác: Keymap của họ được giữ, phím mặc định mới không ghi đè (kiểm tra ở task 1.2).
