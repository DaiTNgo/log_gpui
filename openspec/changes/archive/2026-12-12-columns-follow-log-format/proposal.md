## Why

Mục Columns và hai view đang liệt kê một bộ cột cố định (TIMESTAMP, SOURCE, LEVEL, MODULE, MESSAGE) và bật sẵn chỉ một phần, trong khi thứ quyết định một dòng có những cột nào là Log Format. Với Log Space nhiều file, hiện mỗi file được đọc theo format riêng, nên không có một bộ cột chung rõ ràng cho cả Log Space.

## What Changes

- **Log Space nhiều file có Log Format của riêng nó**, áp cho mọi dòng của mọi file trong Log Space, dù từng file có format khác. **BREAKING**
- **File mở riêng** (Log Space một file) dùng Log Format của chính file đó.
- **"Log Format…" có trên dòng Log Space nhiều file** (mới), và vẫn có trên dòng Log Space một file và dòng file. Format đặt trên dòng file là format riêng của file, dùng khi file được mở một mình.
- **Mục Columns và hai view liệt kê đúng các cột của Log Format đang áp**, cùng tên và thứ tự; SOURCE đứng sau TIMESTAMP khi Log Space có từ hai file. **BREAKING**
- **Mặc định mọi cột của Log Format đều bật** ở Log Space mới. Detected Field vẫn tắt. **BREAKING**
- **"Show all"** ở mục Columns khi có cột của Log Format đang tắt.

Change này sửa hai requirement của capability `column-visibility` (do `hide-columns-in-main-view` thêm), nên phải được archive sau change đó.

**Ngoài phạm vi:**
- Cú pháp Log Format, Format Token, trình soạn (ngoài một dòng ghi chú).
- Đổi thứ tự cột bằng tay, ghim cột.
- Bỏ các con số trong right dock: `right-dock-without-counts`.

## Capabilities

### New Capabilities

- `log-space-format`: Log Format nào áp cho một Log Space, nơi đặt nó, và cách xử lý file có format khác.

### Modified Capabilities

- `column-visibility`: danh sách và thứ tự cột theo Log Format; mặc định bật hết; thêm "Show all".

## Impact

- `crates/log_core`: nơi chọn Log Format khi tách dòng của một Log Space (theo Log Space thay vì theo từng file khi có từ hai file); lưu format của Log Space.
- `crates/log_nsh/src/state.rs` (`Cols`), `grid.rs`, `focus_pane.rs`, `right_dock.rs`: bộ cột động theo Log Format thay cho các field cố định.
- `crates/log_nsh/src/actions.rs`: "Log Format…" cho `Target::Space` của Log Space nhiều file.
- Trình soạn Log Format: dòng ghi chú khi mở từ dòng file của Log Space nhiều file.
- `crates/log_nsh/src/filter_hl.rs`: cột lọc được theo format của Log Space.
- Test: `columns`, `spaces_sidebar`, `log_format`, `filter_highlights`.
- `CONTEXT.md` (Log Format, Parsed View, Column Header, Source Column), ADR mới về Log Format của Log Space.
