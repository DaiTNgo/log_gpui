## REMOVED Requirements

### Requirement: Search chỉ tìm trên dòng Filter đang hiển thị
**Reason**: Filter không còn ẩn dòng khỏi view (ADR-0008, ADR-0012); thứ quyết định dòng nào view hiện bây giờ là Scope (ADR-0040).
**Migration**: Xem requirement "Search tìm trên dòng trong Scope".

## ADDED Requirements

### Requirement: Search tìm trên dòng trong Scope
Search SHALL tìm, tô và đếm Match trên mọi dòng của Main View, tức mọi dòng trong Scope, và SHALL NOT đếm dòng khớp nhưng nằm ngoài Scope. Filter SHALL NOT đổi số Match. Khi Scope đang tạm dừng (Show all lines), Search SHALL tìm trên mọi dòng.

#### Scenario: Dòng bị Scope ẩn
- **WHEN** Scope ẩn mọi dòng `DEBUG` và người dùng gõ `timeout`, trong đó 5 dòng `DEBUG` có `timeout` và 12 dòng khác có `timeout`
- **THEN** tổng số Match là 12

#### Scenario: Filter không đổi số Match
- **WHEN** Scope rỗng, Filter chỉ giữ `level` = `ERROR`, và 17 dòng có `timeout`
- **THEN** tổng số Match là 17, còn Focus Tab chỉ liệt kê các dòng `ERROR` trong số đó

#### Scenario: Scope tạm dừng
- **WHEN** Scope ẩn `DEBUG`, người dùng chọn Show all lines và gõ `timeout`
- **THEN** tổng số Match là 17
