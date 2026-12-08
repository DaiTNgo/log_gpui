# context-sidebar Specification

## Purpose
Cột bên phải của một view gồm ba Side Panel riêng: Filter, Highlights, Columns. Mỗi panel là một tab bấm để mở, giống các pane trong app code (Terminal, Files, Preview…), và Split cho xem hai panel cùng lúc. Độ rộng cột kéo được. Inspector và Terminal có thể dock dưới các panel (xem inspector).
## Requirements
### Requirement: Đổi độ rộng sidebar
Cạnh trái context sidebar SHALL kéo được để đổi độ rộng, trong khoảng 280–560px, mặc định 320px. Độ rộng SHALL được nhớ.

#### Scenario: Kéo rộng
- **WHEN** người dùng kéo cạnh trái sang trái 120px
- **THEN** sidebar rộng 440px và hai ô Time Range hiện đủ giá trị

### Requirement: Mỗi Side Panel là một tab
Cột bên phải SHALL có một dải tab ở trên, mỗi tab là một Side Panel đang mở (Filter, Highlights, Columns), và SHALL chỉ hiện nội dung của tab đang chọn, chiếm hết chiều cao. Tab SHALL ghi tên panel và một số đếm khi có: Filter là số điều kiện đang bật (màu mờ khi Filter đang pause), Highlights là số rule đang bật. Tab đang chọn SHALL có nút × để đóng panel; tab khác hiện × khi rê chuột. Đóng tab cuối cùng SHALL ẩn cả cột. Nút "+" ở cuối dải tab SHALL mở menu liệt kê Filter, Highlights, Columns (mở lại panel đã đóng, hoặc chuyển tới panel đang mở) cùng Inspector và Terminal (dock chúng dưới các panel).

Dưới dải tab, mỗi panel SHALL có một dòng tóm tắt và nút của panel: Filter ghi số điều kiện hoặc "No conditions — every line shows" và có Pause/Resume khi Filter khác rỗng; Highlights ghi số rule đang bật và có "New rule"; Columns ghi số cột đang hiện. Panel SHALL NOT gập lại được bên trong; muốn ẩn thì đóng tab hoặc chuyển tab.

#### Scenario: Chuyển panel
- **WHEN** Filter đang mở và người dùng bấm tab Highlights
- **THEN** cột bên phải chỉ hiện các Highlight Rule, tab Filter vẫn ghi số điều kiện đang bật

#### Scenario: Mở lại panel đã đóng
- **WHEN** người dùng đã đóng tab Columns rồi chọn "+" › Columns
- **THEN** tab Columns quay lại cuối dải tab và được chọn

### Requirement: Split hai panel
Nút Split trên dải tab SHALL chia cột thành hai vùng trên dưới, mỗi vùng một panel, vùng dưới có dải tab riêng và nút × để bỏ chia. Bấm Split SHALL đưa panel mở kế tiếp xuống vùng dưới; chọn ở vùng trên panel đang nằm dưới SHALL đưa nó lên và bỏ chia. Split SHALL không bấm được khi chỉ có một panel mở.

#### Scenario: Filter và Highlights cùng lúc
- **WHEN** Filter đang chọn, Highlights đang mở, và người dùng bấm Split
- **THEN** Filter ở vùng trên, Highlights ở vùng dưới, mỗi vùng cuộn riêng

### Requirement: Nút panel ở status bar
Bên phải status bar SHALL có một nhóm ba nút Filter, Highlights, Columns (⌘⌥1, ⌘⌥2, ⌘⌥3), mỗi nút sáng khi panel đó đang hiện. Bấm nút của panel đang ẩn SHALL mở cột (nếu đang ẩn) và chọn panel đó; bấm nút của panel đang hiện SHALL ẩn nó, và ẩn cả cột khi không còn panel nào hiện.

#### Scenario: Ẩn cột từ status bar
- **WHEN** chỉ Highlights đang hiện và người dùng bấm nút Highlights ở status bar
- **THEN** cột bên phải ẩn đi; bấm lại thì Highlights hiện lại
