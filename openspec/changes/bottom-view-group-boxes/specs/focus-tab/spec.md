## MODIFIED Requirements

### Requirement: Hành động trên cả Focus Tab
Khung của nhóm Focus trong hàng tab SHALL có nút + tạo Focus Tab mới và nút Copy chép mọi dòng Focus Tab đang mở liệt kê, sau tab cuối của nhóm. Menu chuột phải của tab SHALL có "Duplicate tab", "Close tab", "Bookmark all lines", "Export lines…" và các mục chỗ đặt. Focus Tab SHALL NOT có nút ⋯ và SHALL NOT có "Open in new tab".

#### Scenario: Export từ menu của tab
- **WHEN** người dùng chuột phải tên một Focus Tab và chọn "Export lines…"
- **THEN** hộp lưu file mở ra, và file lưu chứa các dòng tab đang liệt kê, đúng như lưu trữ

#### Scenario: Không còn Open in new tab
- **WHEN** người dùng mở mọi menu của một Focus Tab
- **THEN** không menu nào có "Open in new tab", và khung nhóm Focus không có nút ⋯
