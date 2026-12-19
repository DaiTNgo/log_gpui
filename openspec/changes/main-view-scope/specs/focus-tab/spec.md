## ADDED Requirements

### Requirement: Dòng của Focus Tab là dòng đã giữ
Một Focus Tab SHALL liệt kê các dòng đã giữ (trong Scope) qua cả Filter lẫn Search Expression, cộng các dòng đã giữ có Bookmark (xem requirement kế tiếp), rồi Find Filter của tab thu hẹp tiếp khi bật. Dòng ngoài Scope không được giữ nên SHALL NOT bao giờ được liệt kê.

#### Scenario: Search trong Scope
- **WHEN** Scope ẩn tag `chatty` và Search là `timeout`
- **THEN** Focus Tab liệt kê các dòng có `timeout` không thuộc `chatty`

### Requirement: Dòng có Bookmark luôn có trong Focus Tab
Một dòng đã giữ thuộc một Bookmark của Log Space SHALL được mọi Focus Tab liệt kê dù Filter hay Search loại nó, khi Filter hoặc Search có điều kiện. Dòng đó SHALL hiện với màu chữ mờ và vạch Bookmark ở Gutter, tooltip ghi "Kept by Bookmark <số>". Nó SHALL NOT được tính vào "<N> lines" của thanh Find; thanh Find SHALL ghi thêm "+<M> bookmarked" khi có. Find Filter SHALL vẫn thu hẹp các dòng này như mọi dòng khác.

#### Scenario: Dòng đã đánh dấu bị Filter loại
- **WHEN** dòng 120 thuộc Bookmark 2, Filter chỉ giữ `level` = `ERROR` và dòng 120 là `INFO`
- **THEN** Focus Tab vẫn liệt kê dòng 120 với chữ mờ, tooltip ghi "Kept by Bookmark 2", và thanh Find ghi "+1 bookmarked"

#### Scenario: Find Filter vẫn thu hẹp
- **WHEN** dòng 120 được giữ vì Bookmark 2, Find Filter đang bật với `payment` và dòng 120 không chứa `payment`
- **THEN** Focus Tab không liệt kê dòng 120
