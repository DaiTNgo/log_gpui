## REMOVED Requirements

### Requirement: Search chỉ tìm trên dòng Filter đang hiển thị
**Reason**: Filter không còn ẩn dòng khỏi view (ADR-0008, ADR-0012); thứ quyết định dòng nào có trong view bây giờ là Scope, ngay lúc nạp dòng (ADR-0040).
**Migration**: Xem requirement "Search tìm trên các dòng đã giữ".

## ADDED Requirements

### Requirement: Search tìm trên các dòng đã giữ
Search SHALL tìm, tô và đếm Match trên mọi dòng đã giữ, tức mọi dòng của Main View. Dòng ngoài Scope không được giữ nên SHALL NOT bao giờ là Match. Filter SHALL NOT đổi số Match.

#### Scenario: Dòng bị Scope bỏ
- **WHEN** Scope ẩn mọi dòng `DEBUG` của một file, trong đó 5 dòng `DEBUG` có `timeout` và 12 dòng khác có `timeout`, và người dùng gõ `timeout`
- **THEN** tổng số Match là 12

#### Scenario: Filter không đổi số Match
- **WHEN** Scope rỗng, Filter chỉ giữ `level` = `ERROR`, và 17 dòng có `timeout`
- **THEN** tổng số Match là 17, còn Focus Tab chỉ liệt kê các dòng `ERROR` trong số đó

#### Scenario: Tắt Scope trên file tĩnh
- **WHEN** Scope ẩn `DEBUG` trên một file `.log`, người dùng chọn Show all lines và app đọc lại file xong
- **THEN** tổng số Match của `timeout` là 17
