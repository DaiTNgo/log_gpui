## Why

Menu chuột phải của Log Space (cũng là menu ⋯ của dock Log Spaces) đang lặp lại Pause/Resume, Clear và Load more, là các nút đã nằm sẵn ở thanh trên và trong view của tab log. Trong khi đó nó thiếu ba việc chỉ làm được trên chính Log Space: thêm file vào một Static Log Space, kết nối lại khi Device mất kết nối, và nhảy sang Device mà Live Log Space đang đọc.

## What Changes

- **Bỏ khỏi menu của Live Log Space và file của nó**: Pause/Resume, Clear, Load more. Ba việc này vẫn ở chỗ cũ: nút Pause/Resume và Clear ở thanh trên, nút "Load more" trong view, và Command Palette.
- **Thêm "Add files…"** vào menu của dòng Static Log Space: mở Open Files với đích đã chọn sẵn là Log Space đó.
- **Thêm "Reconnect"** vào menu của dòng Live Log Space, chỉ khi có file của nó đang mất kết nối: thử kết nối lại ngay, như "Retry now" trên Break.
- **Thêm "Open Device"** vào menu của dòng Live Log Space đọc từ một Device: mở tab của Device đó.
- **Thứ tự mới của menu Live**: nguồn (Follow other files…, Reconnect, Open Device), rồi lưu và sao chép (Download, Save output as .log…, Download remote files…, Open in new Log Space, Copy path / Copy command), rồi Rename… và Remove.
- Menu ⋯ của dock và menu chuột phải vẫn là một menu, cùng mục, cùng thứ tự.

**Ngoài phạm vi:**
- Không thêm Open/Close vào menu: tab đã có Close, click vào dòng là mở.
- Không thêm "Show only this file": Filter trên cột Source và "Open in new Log Space" đã làm được.
- Không thêm Reload: Static Log Space tự đọc lại khi file đổi.
- "Sort files by" (đã có trong spec `log-space`) không đổi.
- Menu chuột phải của Device, của dòng log và của vùng chọn: change khác.

## Capabilities

### New Capabilities

(không có)

### Modified Capabilities

- `log-space`: Requirement "Hành động theo loại file" bỏ Pause/Resume, Clear và Load more khỏi menu, thêm Add files…, Reconnect, Open Device và ghi thứ tự mới; Requirement "Loại file theo loại Log Space" sửa hai Scenario về menu cho khớp (Static có "Add files…", Live có "Follow other files…").

## Impact

- `crates/log_nsh/src/live/ui.rs` (`menu_items`): bỏ ba mục, thêm Reconnect và Open Device, đổi thứ tự.
- `crates/log_nsh/src/actions.rs` (`menu_items`): thêm "Add files…" cho `Target::Space` của Static Log Space.
- `crates/log_nsh/src/live/mod.rs`: kết nối lại theo id của Log Space, không chỉ Log Space đang hiện.
- `crates/log_nsh/src/state.rs` / `picker_ui.rs`: mở Open Files với đích chọn sẵn.
- `crates/log_nsh/tests/spaces_sidebar.rs`, `crates/log_nsh/tests/live.rs`: danh sách mục mong đợi của menu.
- Không đổi dữ liệu đã lưu, Keymap hay Command Palette.
