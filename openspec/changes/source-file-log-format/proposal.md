## Why

Trong một Log Space nhiều file, một Source File Shown Alone hiện đang đọc bằng Log Space's Log Format, nên không cách nào xem riêng một file bằng format của chính nó mà vẫn ở trong Log Space đó; còn format chọn trên dòng file lại là File's Own Log Format, áp cho mọi nơi có file đó. Người dùng muốn mỗi file giữ format riêng khi xem riêng, và khi chọn format cho Log Space thì được hỏi có dùng nó cho mọi file luôn không (ADR-0029).

## What Changes

- Thêm **Source File's Log Format**: format một Source File đọc khi Shown Alone, giữ bởi Log Space; không có thì dùng File's Own Log Format, rồi glob, rồi Auto-detect.
- Source File Shown Alone đọc bằng Source File's Log Format; format khác Log Space's Log Format thì file được đọc lại ở nền (progress, dòng hiện dần), giữ kết quả đến khi đóng Log Space. Cột theo format của file.
- Chọn Log Space's Log Format: khi có Source File đọc riêng bằng format khác, hiện card liệt kê tối đa 3 file ("and N more") với "Keep their formats" / "Use ‹format› for every file"; Esc giữ format của các file. "Every" ghi format (cả Auto-detect) vào từng Source File, một lần. Một ⌘Z trả lại cả format của Log Space và của các Source File.
- **BREAKING (hành vi)**: submenu "Log Format" trên dòng file của Log Space nhiều file đặt Source File's Log Format trong Log Space đó, không còn đặt File's Own Log Format.
- Chip Log Format trên status bar khi Shown Alone hiện Source File's Log Format; "Use another…" trong editor mở từ đó đặt Source File's Log Format.
- "Open in new Log Space" trên dòng file mang Source File's Log Format sang. Log Space còn một file đọc bằng Source File's Log Format, không có thì File's Own Log Format.
- Live Log Space giữ Source File's Log Format theo tên file.
- MCP `log_space.set_format` thêm `every` (mặc định false); với `file`, đặt Source File's Log Format.
- Log Space nhiều file lưu từ bản cũ: khi nạp, mỗi Source File nhận Log Space's Log Format, để xem riêng không đổi.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `log-space-format`: thêm Source File's Log Format và cách Shown Alone đọc; dòng file đặt format trong Log Space; chọn format Log Space hỏi "every"; Log Space còn một file và "Open in new Log Space" dùng Source File's Log Format; chip status bar và "Use another…"; MCP `every`; nâng cấp Log Space cũ.

## Impact

- `crates/log_nsh/src/log_format_ui.rs` (`set_space_format`, `set_file_format`, `file_format_items`, `Origin`, "Use another…"), `space.rs` (`Space::alone`, `open_in`), `actions.rs` (`show_file`, submenu dòng file, Open in new Log Space), `saved.rs` (`SpaceEntry` thêm format theo Source File, nâng cấp), `state.rs` (`Undo`), card hỏi (theo `space_ask.rs`), `status_bar.rs` (chip), `space_cmds.rs` (`set_format`), `live/` (`set_format`, theo tên file).
- `log_core::log_format::space_format` giữ nguyên cho Log Space nhiều file; thêm cách chọn format cho một Source File.
- Tài liệu: CONTEXT.md (đã cập nhật), ADR-0029 (đã có), ADR-0022 (đã ghi dòng thay đổi).
