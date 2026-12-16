## MODIFIED Requirements

### Requirement: Log Space được lưu qua lần khởi động
Hệ thống SHALL lưu mọi Log Space và khôi phục chúng khi khởi động. Mỗi Log Space SHALL giữ: tên, loại (Static hay Live), danh sách file (file local, kể cả Unpacked File, Remote Copy, Remote File và Live Glob kèm Device và Starting Time; Log Space mới SHALL NOT lưu Archive Entry), thứ tự file, công tắc Log Name Column, Highlight Rule (Template đang theo hoặc danh sách riêng, kèm trạng thái bật/tắt của từng rule và việc "Bỏ qua" báo Template đổi), chế độ xem và Bookmark của Static Log Space. Filter và Time Range của Log Space và của File View SHALL NOT được giữ, theo spec `log-filter`. Search Expression, các Focus Tab, Focus Find và Find Filter SHALL NOT được giữ, theo spec `focus-group`. Vị trí cuộn và dòng đang chọn SHALL NOT được giữ. Một thay đổi SHALL được ghi mà không cần người dùng lưu.

#### Scenario: Thoát rồi mở lại
- **WHEN** Static Log Space "Payment" có Filter `level = ERROR`, Search `timeout`, hai Focus Tab và theo Highlight Template "Default", người dùng thoát rồi mở lại app và mở "Payment"
- **THEN** "Payment" có đúng các file đó, vẫn theo "Default", không có Filter, ô Search rỗng, và chỉ có một Focus Tab

#### Scenario: Filter theo từng Log Space
- **WHEN** "Payment" có Filter `level = ERROR`, "Auth" không có Filter, và người dùng chuyển từ tab "Payment" sang tab "Auth"
- **THEN** "Auth" hiện mọi dòng, và chuyển lại "Payment" vẫn có Filter `level = ERROR`
