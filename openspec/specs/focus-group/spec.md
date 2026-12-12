# focus-group Specification

## Purpose
TBD - created by archiving change shared-search-focus-group. Update Purpose after archive.
## Requirements
### Requirement: Một Search cho cả Log Space
Mỗi Log Space SHALL có đúng một Search Expression và một công tắc Regex của Search. Ô Search ở view bar của Main View SHALL sửa Search Expression đó. Mọi Focus Tab của Log Space SHALL nhận cùng tập dòng: các dòng qua cả Filter và Search Expression. Chuyển giữa các Focus Tab SHALL NOT đổi nội dung ô Search, SHALL NOT đổi Match được đánh dấu ở Main View, và SHALL NOT chạy lại Search.

#### Scenario: Chuyển Focus Tab
- **WHEN** Search là `timeout`, Log Space có Focus Tab 1 và 2, và người dùng bấm từ tab 1 sang tab 2
- **THEN** ô Search vẫn ghi `timeout` và Main View vẫn đánh dấu các Match của `timeout`

#### Scenario: Đổi Search áp dụng cho mọi tab
- **WHEN** Log Space có hai Focus Tab với Find Filter tắt, và người dùng đổi Search từ `timeout` thành `refused`
- **THEN** cả hai tab liệt kê các dòng qua Filter và có `refused`

#### Scenario: Hai Log Space
- **WHEN** Log Space "Payment" có Search `timeout` và người dùng chuyển sang tab Log Space "Auth" chưa có Search
- **THEN** ô Search rỗng ở "Auth", và quay lại "Payment" thì ô Search ghi `timeout`

### Requirement: Focus Find và Find Filter riêng từng Focus Tab
Mỗi Focus Tab SHALL giữ riêng text Focus Find, công tắc Regex của Focus Find và Find Filter. Một Focus Tab SHALL liệt kê các dòng qua Filter và Search của Log Space; khi Find Filter của tab bật và text Focus Find khác rỗng, tab SHALL chỉ liệt kê những dòng trong số đó mà Focus Find tìm thấy. Focus Tab mới SHALL bắt đầu với Focus Find rỗng và Find Filter tắt. "Duplicate tab" SHALL tạo tab mới có cùng text Focus Find, cùng Regex của Focus Find và cùng Find Filter.

#### Scenario: Hai tab soi hai thứ
- **WHEN** Search là `payment`, tab 1 có Focus Find `user=42` với Find Filter bật, tab 2 có Focus Find `user=77` với Find Filter bật
- **THEN** tab 1 chỉ liệt kê các dòng `payment` có `user=42`, và tab 2 chỉ liệt kê các dòng `payment` có `user=77`

#### Scenario: Find Filter tắt
- **WHEN** tab 1 có Focus Find `user=42` và Find Filter tắt
- **THEN** tab 1 liệt kê mọi dòng qua Filter và Search, và Focus Find chỉ dùng để nhảy giữa các chỗ tìm thấy

#### Scenario: Tab mới
- **WHEN** người dùng tạo một Focus Tab mới
- **THEN** tab mới có Focus Find rỗng, Find Filter tắt, và liệt kê mọi dòng qua Filter và Search

#### Scenario: Duplicate tab
- **WHEN** tab 1 có Focus Find `user=42` với Find Filter bật và người dùng chọn "Duplicate tab"
- **THEN** tab mới có Focus Find `user=42` với Find Filter bật

### Requirement: Số của Focus Tab
Khi Log Space chỉ có một Focus Tab, tab đó SHALL NOT hiện số. Khi có từ hai Focus Tab, mỗi tab SHALL hiện một số, bắt đầu từ 1; tab mới SHALL nhận số kế tiếp sau số lớn nhất đang có, và số SHALL NOT được dùng lại khi còn từ hai tab. Khi đóng bớt còn một Focus Tab, tab còn lại SHALL trở lại không số, và số của nó SHALL là 1 cho lần đánh số sau. Focus Tab cuối cùng SHALL NOT đóng được.

#### Scenario: Một tab
- **WHEN** Log Space vừa mở, có một Focus Tab
- **THEN** tab đó không hiện số

#### Scenario: Tab thứ hai
- **WHEN** Log Space có một Focus Tab và người dùng tạo tab mới
- **THEN** hai tab hiện số 1 và 2

#### Scenario: Số không dùng lại
- **WHEN** có tab 1, 2, 3, người dùng đóng tab 2 rồi tạo tab mới
- **THEN** các tab hiện số 1, 3 và 4

#### Scenario: Còn một tab
- **WHEN** có tab 1 và 3, người dùng đóng tab 1 rồi tạo tab mới
- **THEN** sau khi đóng, tab còn lại không hiện số; sau khi tạo, hai tab hiện số 1 và 2

### Requirement: Tiêu đề cửa sổ riêng của Focus Tab
Khi một Focus Tab mở trong cửa sổ riêng, tiêu đề cửa sổ SHALL là Search Expression của Log Space; khi Find Filter của tab đang bật và text Focus Find khác rỗng, tiêu đề SHALL thêm " · " và text Focus Find. Khi Search rỗng, tiêu đề SHALL là tên Log Space. Tiêu đề SHALL đổi theo ngay khi Search, Focus Find hay Find Filter đổi.

#### Scenario: Chỉ có Search
- **WHEN** Search là `timeout && payment`, Find Filter của tab tắt, và người dùng mở tab trong cửa sổ riêng
- **THEN** tiêu đề cửa sổ là `timeout && payment`

#### Scenario: Có Find Filter
- **WHEN** Search là `timeout`, tab có Focus Find `user=42` với Find Filter bật, và tab ở cửa sổ riêng
- **THEN** tiêu đề cửa sổ là `timeout · user=42`

#### Scenario: Search rỗng
- **WHEN** Search rỗng và một Focus Tab của Log Space "Payment" ở cửa sổ riêng
- **THEN** tiêu đề cửa sổ là "Payment"

#### Scenario: Đổi Search
- **WHEN** cửa sổ riêng đang có tiêu đề `timeout` và người dùng đổi Search thành `refused`
- **THEN** tiêu đề cửa sổ thành `refused`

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

#### Scenario: Filter vẫn được nhớ
- **WHEN** "Payment" có Filter `level = ERROR` và Search `timeout`, người dùng thoát app rồi mở lại
- **THEN** "Payment" vẫn có Filter `level = ERROR`, và ô Search rỗng

