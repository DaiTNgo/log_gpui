# highlight-rule

## Purpose
Highlight Rule tô màu hàng theo giá trị một cột, thuộc Project.
## Requirements
### Requirement: Highlight Rule trên một cột
Hệ thống SHALL cho tạo Highlight Rule gồm một cột, một tập điều kiện giá trị và một màu. Điều kiện SHALL viết giống Filter: Filter Value được tick (so bằng nhau, không phân biệt hoa thường) hoặc Custom Value (chứa chuỗi). Các điều kiện trong một rule SHALL nối bằng OR.

#### Scenario: Nhiều giá trị
- **WHEN** rule màu cam có cột `module` với giá trị `DB` và `CACHE`
- **THEN** mọi hàng có `module` là `DB` hoặc `CACHE` được tô cam

#### Scenario: Chứa chuỗi trên MESSAGE
- **WHEN** rule màu đỏ có cột MESSAGE với Custom Value `timeout`
- **THEN** mọi hàng có MESSAGE chứa `timeout` được tô đỏ

### Requirement: Cột dùng được cho Highlight Rule
Hệ thống SHALL cho tạo Highlight Rule trên mọi Filterable Column, kể cả Source Column. Trên cột MESSAGE, hệ thống SHALL chỉ cho dùng Custom Value. Hệ thống SHALL NOT cho tạo Highlight Rule trên TIMESTAMP. Hàng không có giá trị ở cột của rule SHALL NOT khớp rule đó.

#### Scenario: Tô theo file
- **WHEN** rule màu tím có Source Column với giá trị `worker.log`
- **THEN** mọi hàng của `worker.log` trong Log Space được tô tím

#### Scenario: Không có TIMESTAMP
- **WHEN** người dùng mở form "+ Add rule"
- **THEN** danh sách cột không có TIMESTAMP

### Requirement: Cách tô của Highlight Rule
Hệ thống SHALL tô nền cả hàng khớp bằng sắc độ nhạt của màu rule, và tô ô thỏa điều kiện bằng sắc độ đậm hơn.

#### Scenario: Hàng khớp
- **WHEN** hàng có `module` = `DB` khớp rule màu cam
- **THEN** nền cả hàng là cam nhạt và ô `module` là cam đậm hơn

### Requirement: Highlight Rule ở view và Bottom View
Hệ thống SHALL áp dụng Highlight Rule trong Parsed View của Log Space và File View, và trong Bottom View. Highlight Rule SHALL NOT ẩn hay hiện hàng nào.

#### Scenario: Bottom View
- **WHEN** rule `module` = `DB` đang bật và Focus Tab đang mở liệt kê một dòng `DB`
- **THEN** dòng đó trong Bottom View có màu của rule

### Requirement: Thứ tự ưu tiên
Khi một hàng khớp nhiều rule, hệ thống SHALL tô theo rule đứng trên cùng trong danh sách. Người dùng SHALL kéo thả để đổi thứ tự.

#### Scenario: Hai rule cùng khớp
- **WHEN** rule cam `module` = `DB` đứng trên rule xanh MESSAGE chứa `timeout`, và một hàng khớp cả hai
- **THEN** hàng đó được tô cam

#### Scenario: Đổi thứ tự
- **WHEN** người dùng kéo rule xanh lên trên rule cam
- **THEN** hàng đó được tô xanh

### Requirement: Highlight Rule thuộc Project
Hệ thống SHALL dùng chung Highlight Rule cho mọi Log Space trong một Project, tự lưu và khôi phục khi khởi động lại. Mỗi rule SHALL có công tắc bật/tắt; tắt rule SHALL giữ rule trong danh sách nhưng không tô.

#### Scenario: Log Space khác
- **WHEN** rule `module` = `DB` được tạo khi đang mở Log Space "Payment", rồi người dùng mở Log Space "Auth" cùng Project
- **THEN** các hàng `DB` trong "Auth" cũng được tô

#### Scenario: Tắt rule
- **WHEN** người dùng tắt rule `module` = `DB`
- **THEN** các hàng `DB` không còn được tô và rule vẫn nằm trong danh sách

### Requirement: Mục Highlights
Context sidebar SHALL có mục Highlights liệt kê các rule theo thứ tự ưu tiên. Mỗi rule SHALL hiện ô màu, điều kiện trên một dòng, công tắc bật/tắt và nút xoá; mục SHALL NOT hiện số hàng khớp. Kéo hàng của rule SHALL đổi thứ tự.

Đầu mục SHALL có ô New rule để gõ điều kiện, là `CỘT = giá trị` cho một cột của Log Space hoặc một Search Expression trên cả dòng, kèm các ô màu để chọn và nút thêm. Điều kiện không đọc được SHALL NOT tạo rule, và mục SHALL ghi lý do. Rule mới SHALL nằm cuối danh sách.

Bấm ô màu của một rule SHALL cho chọn màu khác. Double click điều kiện của một rule SHALL cho sửa nó tại chỗ: Enter SHALL nhận điều kiện mới nếu đọc được, giữ nguyên vị trí, màu và trạng thái bật/tắt của rule; điều kiện không đọc được SHALL giữ ô sửa mở và ghi lý do; Esc SHALL huỷ. Sửa điều kiện, đổi màu, đổi thứ tự và xoá rule SHALL hoàn tác được bằng Undo.

Rule có điều kiện trên một cột mà Log Space đang xem không có SHALL hiện mờ trong danh sách và SHALL NOT tô hàng nào ở Log Space đó.

#### Scenario: Thêm rule
- **WHEN** người dùng gõ `MODULE = DB` vào ô New rule, chọn màu cam rồi bấm nút thêm
- **THEN** rule mới nằm cuối danh sách và các hàng `DB` được tô cam

#### Scenario: Điều kiện không đọc được
- **WHEN** người dùng bấm nút thêm khi ô New rule rỗng
- **THEN** không có rule mới, và mục ghi cần gõ một giá trị cột hoặc chữ cần tìm

#### Scenario: Đổi màu
- **WHEN** người dùng bấm ô màu của một rule và chọn màu khác
- **THEN** các hàng khớp đổi sang màu mới

#### Scenario: Sửa điều kiện
- **WHEN** người dùng double click rule `MODULE = DB`, sửa thành `MODULE = API` rồi nhấn Enter
- **THEN** rule ghi `MODULE = API` ở đúng vị trí và màu cũ, các hàng `API` được tô và các hàng `DB` không còn được tô

#### Scenario: Huỷ sửa
- **WHEN** người dùng đang sửa một rule rồi nhấn Esc
- **THEN** rule như trước khi sửa

#### Scenario: Sửa thành điều kiện sai
- **WHEN** người dùng xoá hết điều kiện của một rule đang sửa rồi nhấn Enter
- **THEN** ô sửa vẫn mở kèm lý do, và rule chưa đổi

#### Scenario: Không có số đếm
- **WHEN** rule `MODULE = DB` khớp 120 hàng
- **THEN** hàng của rule trong mục Highlights không ghi con số nào

#### Scenario: Cột không có ở Log Space này
- **WHEN** Project có rule `MODULE = DB` và người dùng mở một Log Space có Log Format không có cột MODULE
- **THEN** rule hiện mờ trong mục Highlights, và không hàng nào được tô bởi nó

