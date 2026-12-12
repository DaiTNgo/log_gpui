## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: Show all
Mục Columns SHALL có "Show all" khi có ít nhất một cột của Log Format, hoặc SOURCE, đang bị tắt. Bấm SHALL bật lại các cột đó và SHALL NOT bật Detected Field nào. Thao tác SHALL hoàn tác được bằng Undo. Khi không có cột nào như vậy đang tắt, "Show all" SHALL NOT hiện.

#### Scenario: Bật lại hết
- **WHEN** LEVEL và MODULE đang tắt, Detected Field `region` đang tắt, và người dùng bấm "Show all"
- **THEN** LEVEL và MODULE hiện, `region` vẫn tắt, và nhãn "hidden" ở Column Header biến mất

#### Scenario: Không có gì để bật
- **WHEN** mọi cột của Log Format đang bật
- **THEN** mục Columns không có "Show all"
