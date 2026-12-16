## MODIFIED Requirements

### Requirement: Search và nhóm Focus Tab không nhớ qua lần mở lại
Search Expression, công tắc Regex của Search, các Focus Tab, text Focus Find và Find Filter SHALL được giữ khi người dùng chuyển sang tab Log Space khác rồi quay lại trong cùng một lần chạy app, kể cả khi tab đã thành Warm Tab hay Dormant Tab. Chúng SHALL NOT được giữ khi Log Space bị đóng rồi mở lại, hay khi app thoát rồi mở lại: Log Space SHALL mở ra với Search rỗng, Regex tắt, và đúng một Focus Tab có Focus Find rỗng và Find Filter tắt.

#### Scenario: Chuyển qua lại trong phiên
- **WHEN** "Payment" có Search `timeout` và hai Focus Tab, người dùng sang "Auth" rồi quay lại "Payment"
- **THEN** "Payment" vẫn có Search `timeout` và hai Focus Tab như trước

#### Scenario: Thoát rồi mở lại app
- **WHEN** "Payment" có Search `timeout` và Focus Tab 2 với Focus Find `user=42`, người dùng thoát app rồi mở lại
- **THEN** "Payment" có ô Search rỗng và một Focus Tab không số, Focus Find rỗng

#### Scenario: Đóng rồi mở lại Log Space
- **WHEN** người dùng đóng tab "Payment" đang có Search `timeout` rồi mở lại "Payment" từ dock Log Spaces
- **THEN** ô Search rỗng và có một Focus Tab

#### Scenario: Filter cũng không còn sau khi mở lại app
- **WHEN** "Payment" có Filter `level = ERROR` và Search `timeout`, người dùng thoát app rồi mở lại
- **THEN** "Payment" không có Filter nào, và ô Search rỗng
