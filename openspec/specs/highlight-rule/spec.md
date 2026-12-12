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
Context sidebar SHALL có mục Highlights liệt kê các rule theo thứ tự ưu tiên. Mỗi rule SHALL hiện ô màu, mô tả một dòng (cột và giá trị), số hàng khớp trong view đang mở và công tắc bật/tắt. Kéo cả hàng SHALL đổi thứ tự. Xoá rule SHALL làm được từ menu chuột phải của hàng, hoặc nút "⋯" hiện khi trỏ vào hàng.

Nút "+" trên header của mục SHALL mở form New rule: chọn cột, khối chọn giá trị dùng chung với Filter, và 8 màu kèm nút "…" mở Highlight Palette. Bấm "+" khi form đang mở SHALL giữ nguyên nội dung form.

#### Scenario: Thêm rule
- **WHEN** người dùng bấm "+", chọn cột `module`, tick `DB`, chọn màu cam rồi bấm Add
- **THEN** rule mới nằm cuối danh sách và các hàng `DB` được tô cam

#### Scenario: Đổi màu
- **WHEN** người dùng bấm ô màu của một rule và chọn màu khác
- **THEN** các hàng khớp đổi sang màu mới

#### Scenario: Bấm "+" lần nữa
- **WHEN** form New rule đang mở với `DB` đã tick và người dùng bấm "+" lần nữa
- **THEN** form vẫn có `DB` đã tick

### Requirement: Tạo nhanh từ ô
Selection Menu SHALL có "Highlight rows where <cột> = <giá trị>…" khi vùng chọn phủ trọn giá trị một ô, hoặc khi chuột phải lên một ô mà không có vùng chọn. Mục này mở form New rule đã điền cột, giá trị và màu kế tiếp trong palette. Trên MESSAGE, giá trị là text đã chọn và được dùng làm Custom Value. Mục này SHALL NOT có trên TIMESTAMP.

#### Scenario: Tạo nhanh
- **WHEN** người dùng chuột phải lên ô `module` có giá trị `DB`, chọn "Highlight rows where module = DB…" rồi bấm Add
- **THEN** rule `module` = `DB` xuất hiện trong mục Highlights và các hàng `DB` được tô

#### Scenario: Không có trên TIMESTAMP
- **WHEN** người dùng chuột phải lên một ô TIMESTAMP
- **THEN** menu không có "Highlight rows where …"

