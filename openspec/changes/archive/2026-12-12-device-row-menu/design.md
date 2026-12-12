## Context

- `dock.rs`: `row(w, d)` vẽ icon loại kết nối, chấm trạng thái, tên, `d.short()`; `on_press`: một lần gọi `open_settings`, hai lần gọi `open`. Không có `on_context_menu`.
- `mod.rs`: `add_device(w)` tạo Device với `Store::free_name("new-device")`, `store.put`, `w.dev.reload()`, mở tab ở Settings. `d.full()` là địa chỉ đầy đủ (dùng ở tooltip).
- `settings.rs`: mục Remove hỏi "Delete {n}? This cannot be undone." với nút Delete và Cancel; `remove(w, name)` gọi `disconnect`, `store.remove`, đóng tab, bỏ `rt`. Ghi chú của mục: "Log Spaces that read from this device keep the lines they already have."
- Mật khẩu: "kept in the Keychain only if you say so"; passphrase của key hỏi khi kết nối.
- Menu ở nơi khác dùng `popup_menu` / `popup_menu_at` với `MenuItem`.

Người dùng đã chốt: chỉ ba mục Duplicate, Copy address, Delete Device…; không lặp việc đã có ở chỗ khác.

## Goals / Non-Goals

**Goals:**

- Ba việc hay cần trên một Device làm được ngay từ danh sách.
- Xoá từ menu và xoá từ Settings cho cùng kết quả.

**Non-Goals:**

- Không thêm lối kết nối hay ngắt kết nối thứ hai.
- Không Undo cho xoá Device (giữ cách hỏi lại hiện có).

## Decisions

### 1. Menu

`row` thêm `on_context_menu` mở `popup_menu_at` với: Duplicate, Copy address, dấu ngăn, Delete Device…. Chuột phải không mở tab và không đổi Device đang hiện.

### 2. Duplicate

`duplicate(w, name)`: nạp Device, đặt tên `store.free_name("<tên> copy")` (trùng thì "<tên> copy 2", theo cách `free_name` đang làm), giữ loại kết nối, địa chỉ, cổng, user, cách đăng nhập, jump host, đường dẫn log, tags và Device Variables. Không chép: mật khẩu hay passphrase trong Keychain (khoá theo tên Device, bản sao không có mục nào), trạng thái kết nối, host key đã tin thì vẫn theo địa chỉ như cũ. Dòng "Imported from ~/.ssh/config" không chép: bản sao là Device do người dùng tạo.

Sau khi lưu: `w.dev.reload()`, mở tab của bản sao ở Device Settings, không kết nối. Lỗi lưu: báo "Could not add a Device: …" như `add_device`.

### 3. Copy address

Chép `d.full()` vào clipboard và báo "Copied <địa chỉ>" ở status bar. Đúng chuỗi mà tooltip của dòng đang ghi, cho mọi loại kết nối (SSH: `user@host:port`; Serial: đường dẫn cổng và tốc độ; ADB: serial của thiết bị).

### 4. Delete Device…

Chọn mục này biến dòng Device thành dòng hỏi ngay tại chỗ: "Delete <tên>? This cannot be undone." với nút Delete và Cancel, cùng câu với Device Settings. Esc hoặc bấm ra ngoài là Cancel. Delete gọi cùng hàm `remove` (chuyển từ `settings.rs` sang `mod.rs`): ngắt kết nối của tab, xoá khỏi Store, đóng tab của Device nếu đang mở. Live Log Space đang đọc Device giữ các dòng đã có, như ghi chú ở Settings.

Cân nhắc khác: mở tab Device ở Settings với câu hỏi đã hiện. Loại: mở một tab chỉ để xoá nó.

## Risks / Trade-offs

- [Bản sao trùng địa chỉ với bản gốc nếu người dùng quên sửa] → Mở ngay ở Settings với tên "… copy"; hai Device cùng địa chỉ vẫn hợp lệ.
- [Xoá nhầm từ menu] → Vẫn có bước hỏi lại, và Delete Device… nằm cuối menu sau dấu ngăn.
- [Dòng hỏi xoá hẹp trong dock nhỏ] → Câu hỏi cắt tên Device ở giữa; hai nút luôn hiện đủ.

## Open Questions

(không có)
