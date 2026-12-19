## MODIFIED Requirements

### Requirement: Không có danh sách Marker
Hệ thống SHALL NOT có panel hay danh sách Marker, và Marker SHALL NOT có ghi chú. Bookmarks Tab SHALL chỉ liệt kê Bookmark, không liệt kê Marker. Overview ruler SHALL hiện một vạch trung tính cho mỗi dòng có Marker (không dùng màu của Marker, xem `overview-ruler`); bấm sát vạch SHALL cuộn tới dòng đó. Màu thật của Marker SHALL chỉ hiện trong Ruler Lens ở chế độ hẹp (xem `ruler-lens`).

#### Scenario: Context sidebar
- **WHEN** người dùng mở context sidebar
- **THEN** không có mục Marker

#### Scenario: Nhảy bằng ruler
- **WHEN** người dùng bấm sát vạch Marker trên overview ruler
- **THEN** canvas cuộn tới dòng có Marker đó

#### Scenario: Màu Marker trên ruler
- **WHEN** một Marker màu hồng nằm trên một dòng
- **THEN** vạch của nó trên ruler có màu trung tính, và màu hồng chỉ hiện trong Ruler Lens ở chế độ hẹp
