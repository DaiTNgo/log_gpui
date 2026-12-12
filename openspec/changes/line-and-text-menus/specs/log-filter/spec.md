## MODIFIED Requirements

### Requirement: Không còn các điểm vào cũ
Hệ thống SHALL NOT có panel "View", danh sách module cố định, "Saved View" hay panel Marker. Lọc theo giá trị SHALL chỉ làm được từ context sidebar; Selection Menu và Line Menu SHALL NOT có mục lọc. Ghim cột trên Column Header, đổi độ rộng cột và Auto-fit SHALL vẫn hoạt động. Cạnh thanh Search SHALL NOT có Quick Settings hay Time Histogram. Density SHALL nằm ở Settings › Log view và Command Palette; hiện/ẩn Source Column SHALL nằm ở panel Columns.

#### Scenario: Các mục của context sidebar
- **WHEN** người dùng mở context sidebar trên Parsed View
- **THEN** các mục là Filter, Highlights và Columns, không có View hay Marker

#### Scenario: Ghim cột vẫn dùng được
- **WHEN** người dùng bấm Pin Toggle trên Column Header `LEVEL`
- **THEN** cột `LEVEL` được ghim như trước

#### Scenario: Density ở Settings
- **WHEN** người dùng mở Settings › Log view
- **THEN** có lựa chọn Density, và thanh Search không có nút Quick Settings

#### Scenario: Menu chuột phải không lọc
- **WHEN** người dùng chọn `POST /checkout` trong ô MESSAGE rồi chuột phải
- **THEN** menu không có "Show only" hay "Hide"
