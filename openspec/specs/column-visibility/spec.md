# column-visibility Specification

## Purpose
TBD - created by archiving change hide-columns-in-main-view. Update Purpose after archive.
## Requirements
### Requirement: Một công tắc cho mỗi cột ở cả hai view
Mục Columns của right dock SHALL liệt kê đúng các cột của Log Format đang áp cho Log Space, với tên và thứ tự như Log Format đặt, và SHALL có một công tắc cho mỗi cột ẩn được; công tắc đó SHALL áp dụng cho cả Main View và Bottom View cùng lúc. Hai view SHALL luôn hiện cùng bộ cột, theo cùng thứ tự với mục Columns: các cột của Log Format theo thứ tự của nó, cột SOURCE ngay sau TIMESTAMP khi Log Space có từ hai file, và các Detected Field đang bật sau các cột của Log Format. Cột mà Log Format không có SHALL NOT xuất hiện trong mục Columns hay trong hai view. Hệ thống SHALL NOT có cách nào ẩn một cột ở view này mà vẫn hiện ở view kia.

#### Scenario: Tắt LEVEL
- **WHEN** người dùng tắt công tắc LEVEL trong mục Columns
- **THEN** cột LEVEL biến khỏi Main View và khỏi Bottom View

#### Scenario: Bật lại
- **WHEN** LEVEL đang tắt và người dùng bật công tắc LEVEL
- **THEN** cột LEVEL hiện lại ở cả hai view, ở vị trí cũ của nó

#### Scenario: Detected Field hiện ở cả hai view
- **WHEN** người dùng bật công tắc của Detected Field `region`
- **THEN** cột `region` hiện ở Main View và ở Bottom View

#### Scenario: Theo thứ tự của Log Format
- **WHEN** Log Format đang áp có các cột TIMESTAMP, PID, LEVEL, THREAD, MESSAGE theo thứ tự đó
- **THEN** mục Columns liệt kê TIMESTAMP, PID, LEVEL, THREAD, MESSAGE theo thứ tự đó, và hai view vẽ cột theo cùng thứ tự

#### Scenario: Format không có MODULE
- **WHEN** Log Format đang áp không có cột MODULE
- **THEN** mục Columns và hai view không có MODULE

#### Scenario: SOURCE trong Log Space nhiều file
- **WHEN** Log Space có hai file
- **THEN** SOURCE đứng ngay sau TIMESTAMP trong mục Columns và trong hai view

### Requirement: TIMESTAMP và MESSAGE luôn hiện
Cột TIMESTAMP và cột MESSAGE SHALL luôn hiện ở cả hai view và SHALL NOT có công tắc. Trong mục Columns, hai cột này SHALL vẫn được liệt kê, kèm ghi chú thay cho công tắc.

#### Scenario: Mục Columns
- **WHEN** người dùng mở mục Columns
- **THEN** TIMESTAMP và MESSAGE có trong danh sách nhưng không có công tắc, còn LEVEL và MODULE có công tắc

#### Scenario: Tắt mọi cột tắt được
- **WHEN** người dùng tắt mọi công tắc trong mục Columns
- **THEN** cả hai view vẫn hiện TIMESTAMP và MESSAGE của mỗi dòng

### Requirement: Ẩn cột không đổi kết quả
Ẩn một cột cố định hay cột từ Log Format SHALL chỉ thôi vẽ cột đó. Filter, Highlight Rule, Search, Value Color và Level Marker SHALL cho cùng kết quả như khi cột đang hiện. Chép dòng (Copy lines, Export lines) SHALL vẫn chép toàn bộ text lưu của dòng.

#### Scenario: Filter trên cột ẩn
- **WHEN** Filter đang giữ `level = ERROR` và người dùng tắt cột LEVEL
- **THEN** Bottom View vẫn liệt kê đúng các dòng ERROR như trước

#### Scenario: Highlight Rule trên cột ẩn
- **WHEN** một Highlight Rule tô các dòng có `module = DB` và người dùng tắt cột MODULE
- **THEN** các dòng đó vẫn được tô

#### Scenario: Chép dòng khi có cột ẩn
- **WHEN** cột LEVEL đang ẩn và người dùng chép một dòng bằng Copy line
- **THEN** text được chép là nguyên dòng lưu trong file, có cả level

### Requirement: Dấu hiệu cột đang ẩn
Khi có ít nhất một cột đã bị người dùng tắt, cuối Column Header của Main View và của Bottom View SHALL hiện nhãn "+N hidden" với N là số cột đó. Detected Field chưa từng được bật SHALL NOT tính vào N. SOURCE SHALL chỉ tính khi Log Space có từ hai file. Bấm nhãn SHALL mở right dock ở mục Columns. Khi không có cột nào bị tắt, nhãn SHALL NOT hiện.

#### Scenario: Hai cột bị tắt
- **WHEN** người dùng đã tắt LEVEL và MODULE
- **THEN** Column Header của cả hai view hiện "+2 hidden"

#### Scenario: Mở Columns từ nhãn
- **WHEN** right dock đang ẩn và người dùng bấm "+2 hidden"
- **THEN** right dock mở ra ở mục Columns

#### Scenario: Detected Field chưa bật không tính
- **WHEN** file có ba Detected Field chưa được bật và người dùng chưa tắt cột nào
- **THEN** Column Header không hiện nhãn "hidden"

### Requirement: Ẩn cột từ Column Header
Chuột phải lên một Column Header, ở Main View hay Bottom View, SHALL mở menu có "Hide column" và "Columns…". "Hide column" SHALL tắt công tắc của cột đó. Column Header của TIMESTAMP và MESSAGE SHALL NOT có "Hide column". "Columns…" SHALL mở right dock ở mục Columns. Ẩn cột SHALL hoàn tác được bằng Undo và SHALL NOT hỏi xác nhận.

#### Scenario: Hide column
- **WHEN** người dùng chuột phải lên Column Header MODULE và chọn "Hide column"
- **THEN** cột MODULE biến khỏi cả hai view, và công tắc MODULE trong mục Columns ở trạng thái tắt

#### Scenario: Undo
- **WHEN** người dùng vừa ẩn MODULE bằng "Hide column" và bấm ⌘Z
- **THEN** cột MODULE hiện lại ở cả hai view

#### Scenario: Header của MESSAGE
- **WHEN** người dùng chuột phải lên Column Header MESSAGE
- **THEN** menu chỉ có "Columns…"

### Requirement: Cột đang ghim bị ẩn
Ẩn một Sticky Column SHALL bỏ ghim của nó. Khi cột hiện lại, nó SHALL NOT tự ghim lại.

#### Scenario: Ẩn cột đang ghim
- **WHEN** MODULE đang là Sticky Column và người dùng tắt công tắc MODULE rồi bật lại
- **THEN** cột MODULE hiện lại ở vị trí tự nhiên của nó, không ghim

### Requirement: Nhớ cột theo từng Log Space
Bộ cột đang bật SHALL được nhớ theo từng Log Space và SHALL được giữ qua lần mở lại app. Một Log Space mới SHALL bắt đầu với mọi cột của Log Format bật, SOURCE theo công tắc "Source Column" trong Settings khi Log Space có từ hai file, và mọi Detected Field tắt. Khi Log Format đang áp đổi, công tắc SHALL được giữ theo tên cột, và cột mới của format SHALL bật.

#### Scenario: Hai Log Space khác bộ cột
- **WHEN** người dùng tắt MODULE ở Log Space "Checkout" rồi chuyển sang Log Space "api-prod"
- **THEN** "api-prod" vẫn hiện MODULE, và quay lại "Checkout" thì MODULE vẫn ẩn

#### Scenario: Mở lại app
- **WHEN** người dùng tắt LEVEL ở "Checkout", thoát app rồi mở lại
- **THEN** "Checkout" mở ra với LEVEL ẩn và Column Header hiện "+1 hidden"

#### Scenario: Log Space mới
- **WHEN** người dùng mở một file mới có Log Format gồm TIMESTAMP, PID, LEVEL, THREAD, MESSAGE thành Log Space mới
- **THEN** cả năm cột hiện, và không có nhãn "hidden"

#### Scenario: Đổi Log Format
- **WHEN** LEVEL đang tắt và người dùng đổi sang một Log Format có LEVEL và thêm cột HOST
- **THEN** LEVEL vẫn tắt và HOST hiện

### Requirement: Mục Columns không hiện số đếm
Mục Columns SHALL NOT hiện số cột đang bật, và SHALL NOT hiện số dòng cạnh một Detected Field: mỗi dòng của mục chỉ có tên cột và công tắc, hoặc ghi chú thay cho công tắc. Các Detected Field SHALL được sắp theo số dòng có field đó, nhiều nhất ở trên. Nhãn "+N hidden" ở Column Header SHALL giữ con số của nó.

#### Scenario: Dòng đầu
- **WHEN** người dùng mở mục Columns với ba cột đang bật
- **THEN** dòng đầu của mục không ghi "3 shown" hay con số nào

#### Scenario: Detected Field
- **WHEN** mục Columns liệt kê Detected Field `user` có ở 1 204 dòng
- **THEN** dòng của `user` chỉ có tên và công tắc

#### Scenario: Nhãn hidden giữ số
- **WHEN** hai cột đang bị tắt
- **THEN** Column Header vẫn ghi "+2 hidden"

### Requirement: Show all
Mục Columns SHALL có "Show all" khi có ít nhất một cột của Log Format, hoặc SOURCE, đang bị tắt. Bấm SHALL bật lại các cột đó và SHALL NOT bật Detected Field nào. Thao tác SHALL hoàn tác được bằng Undo. Khi không có cột nào như vậy đang tắt, "Show all" SHALL NOT hiện.

#### Scenario: Bật lại hết
- **WHEN** LEVEL và MODULE đang tắt, Detected Field `region` đang tắt, và người dùng bấm "Show all"
- **THEN** LEVEL và MODULE hiện, `region` vẫn tắt, và nhãn "hidden" ở Column Header biến mất

#### Scenario: Không có gì để bật
- **WHEN** mọi cột của Log Format đang bật
- **THEN** mục Columns không có "Show all"

