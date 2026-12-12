## MODIFIED Requirements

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
