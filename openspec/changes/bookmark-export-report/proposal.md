## Why

Export của Bookmarks Tab hiện làm mất đúng thứ làm Bookmark có giá trị: ghi chú "vì sao các dòng này quan trọng" và màu highlight. Tên file mặc định là `<space>-bookmarks.log`, và mọi đuôi khác `.md` chỉ ghi dòng log thô. Bản `.md` có note nhưng nhét vào dòng heading, và code block không mang được màu. Người nhận không thấy được từng bước phân tích như người gửi thấy trên UI.

## What Changes

- Export… của Bookmarks Tab SHALL cho ra một bộ hai loại file cùng tên gốc: `<tên>.md` và `<tên>-1.png` (thêm `-2.png`, `-3.png` khi danh sách dài). Hộp thoại không còn đoán định dạng theo đuôi file.
- Markdown mới: ảnh tổng quan ở đầu; mỗi Bookmark là một bước với file và khoảng dòng, giờ, Δt, ghi chú thành đoạn riêng, rồi các dòng log đủ text trong code block. "Copy as Markdown" dùng chung bản Markdown này.
- Ảnh PNG: cả danh sách của Bookmarks Tab vẽ lại bằng `Painter::render` của nsh, dùng chung `paint_of` và các hằng số kích thước, font, màu với thẻ trên UI. Dòng dài cắt bằng "…" như UI; text đủ nằm ở file Markdown. Ảnh bỏ các nút tương tác (×, "+ Add lines", viền Target Bookmark).
- Ảnh vẽ ở độ phân giải gấp đôi, tách thành nhiều ảnh ở ranh giới giữa các thẻ khi vượt giới hạn của nền tảng.
- Thêm test so text giữa ảnh và UI để hai bên không lệch nhau.

## Capabilities

### New Capabilities
- `bookmark-export-report`: bộ export gồm Markdown có đủ ghi chú và ảnh PNG của danh sách Bookmarks, cách đặt tên, cách tách ảnh, và việc ảnh khớp với UI.

### Modified Capabilities
- `bookmark`: Export và Copy as Markdown không còn là "chỉ các dòng" mà mang cả ghi chú, vị trí, giờ và Δt; Export không còn chọn định dạng theo đuôi file.

## Impact

- Code: `crates/log_nsh/src/marks.rs` (`bookmarks_markdown_in`, `export_bookmarks`, `bookmarks_menu`), `crates/log_nsh/src/bookmarks.rs` (dùng chung layout, hằng số, `card_time`), một module mới vẽ ảnh bằng Painter.
- Dependency: không thêm crate. `Painter::render` có trong `nsh-core` 0.9.0 (macOS, Windows, Linux đều có `canvas_render`).
- Test: `crates/log_nsh/tests/exports.rs` và test mới cho Markdown và ảnh.
- Rủi ro đã biết: `Painter::render` chưa được thử trên Cloud PC không GPU (WARP); layout thẻ phải viết hai lần (UI và Painter).
