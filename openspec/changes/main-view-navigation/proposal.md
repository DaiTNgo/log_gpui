## Why

Main View luôn hiện mọi dòng, nên trong file lớn người dùng di chuyển chủ yếu bằng cách nhảy giữa các mốc. Hiện chỉ nhảy được giữa Match và giữa các dòng lỗi; Bookmark và Break là hai loại mốc người dùng tự tạo hoặc quan tâm nhất thì chưa có lệnh. Ngoài ra khoảng lặng giữa hai dòng (chỗ treo, timeout) hiện phải tự trừ nhẩm hai timestamp mới thấy.

## What Changes

- **Lệnh mới "Navigate: Next Bookmark" / "Previous Bookmark"**: nhảy tới dòng đầu của đoạn Bookmark kế tiếp sau (trước) dòng hiện tại.
- **Lệnh mới "Navigate: Next Break" / "Previous Break"**: nhảy tới dòng ngay sau Break kế tiếp. Chỉ có ở Live Log Space.
- Bốn lệnh có trong Command Palette và trang Keymap; không gán sẵn Shortcut.
- **Dấu khoảng lặng (Time Gap)**: khi một dòng cách dòng có timestamp ngay trước nó quá một ngưỡng, Main View vẽ một vạch mảnh ở mép trên của dòng kèm nhãn như "+12.4 s" bắt đầu từ Gutter. Nó không phải một hàng.
- **Setting mới "Time Gap"** ở trang Log View: ngưỡng tính bằng giây, mặc định 5; 0 là tắt.
- **Ghi thành quy tắc** hai hành vi đã chốt: click vào bất kỳ đâu trên một dòng của Main View đặt dòng hiện tại (Bottom View và Inspector đi theo); Static Log Space lần đầu mở ở dòng đầu tiên.
- **Không gập stack trace**: Continuation Line vẫn là hàng riêng (không đổi, ghi lại để khỏi bàn lại).

**Ngoài phạm vi:**
- Dấu khoảng lặng ở Bottom View: các dòng ở đó không liền nhau nên khoảng cách không có nghĩa.
- Δt giữa hai dòng được chọn và Time Range từ dòng: thuộc change về Line Menu.
- Follow cho Static Log Space: đã quyết là không có.

## Capabilities

### New Capabilities

- `view-navigation`: các lệnh nhảy giữa Bookmark và giữa Break, dòng hiện tại khi click trong Main View, và vị trí khi lần đầu mở một Static Log Space.
- `time-gap-mark`: dấu khoảng lặng thời gian trong Main View và Setting ngưỡng của nó.

### Modified Capabilities

(không có)

## Impact

- `crates/log_core/src/keymap.rs`: bốn `Command` mới (`GoNextBookmark`, `GoPrevBookmark`, `GoNextBreak`, `GoPrevBreak`).
- `crates/log_nsh/src/palette_ui.rs`: bốn lệnh `navigate.*`, cạnh `navigate.next_error`.
- `crates/log_nsh/src/marks.rs` / `kept_bookmarks.rs`: tìm dòng Bookmark kế tiếp.
- `crates/log_nsh/src/live/`: tìm Break kế tiếp từ `Info.breaks`.
- `crates/log_nsh/src/grid.rs`: vẽ dấu khoảng lặng ở hàng của Main View.
- `crates/log_nsh/src/prefs.rs`, `settings.rs`: Setting `timeGap`.
- `crates/log_nsh/tests/`: test mới cho điều hướng và dấu khoảng lặng.
- `CONTEXT.md`: thêm thuật ngữ **Time Gap**.
