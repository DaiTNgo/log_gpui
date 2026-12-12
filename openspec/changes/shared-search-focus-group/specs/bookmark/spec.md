## MODIFIED Requirements

### Requirement: Bookmark từ Bottom View
Dòng trong Focus Tab SHALL có Gutter như view: chọn dòng, nút `+`, `B`, Line Menu và vạch Bookmark. Bookmark tạo từ một Focus Tab SHALL có ghi chú điền sẵn gồm, theo thứ tự và cách nhau bằng " · ": Search Expression của Log Space; text Focus Find của tab khi Find Filter của tab đang bật; tóm tắt Filter đang bật (ví dụ "timeout && payment · ERROR, WARN"). Phần nào rỗng SHALL bị bỏ cùng dấu ngăn của nó; người dùng sửa được ghi chú. Chuột phải lên một Focus Tab SHALL có "Bookmark all lines", tạo một Bookmark chứa mọi dòng tab đó đang liệt kê.

#### Scenario: Ghi chú điền sẵn
- **WHEN** Search của Log Space là `payment`, Filter LEVEL là ERROR và WARN, Find Filter của tab tắt, và người dùng bấm `+` ở Gutter một dòng của tab
- **THEN** Bookmark mới có ghi chú "payment · ERROR, WARN"

#### Scenario: Ghi chú có Focus Find
- **WHEN** Search là `payment`, tab có Focus Find `user=42` với Find Filter bật, không có Filter, và người dùng bấm `+` ở Gutter một dòng của tab
- **THEN** Bookmark mới có ghi chú "payment · user=42"

#### Scenario: Bookmark all lines
- **WHEN** Focus Tab liệt kê dòng 12, 40 và 41, người dùng chuột phải lên tab và chọn "Bookmark all lines"
- **THEN** một Bookmark chứa dòng 12, 40, 41 được tạo, với một hàng "⋯" giữa 12 và 40
