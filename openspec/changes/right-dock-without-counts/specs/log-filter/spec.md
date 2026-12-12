## REMOVED Requirements

### Requirement: Hiển thị số giá trị riêng biệt khi chọn cột
**Reason**: Right dock không hiện số đếm; danh sách chọn cột chỉ cần cho biết cột nào lọc được.
**Migration**: Xem "Cột vượt ngưỡng trong danh sách chọn cột": cột vượt 1000 giá trị hiện mờ kèm chữ "too many values", không kèm con số.

### Requirement: Checkbox giá trị với số dòng
**Reason**: Số dòng cạnh mỗi giá trị bị bỏ.
**Migration**: Xem "Checkbox giá trị": cùng hành vi tích và khớp, không có số.

### Requirement: Số đếm không đổi theo Filter khác
**Reason**: Không còn số đếm nào được hiện.
**Migration**: Xem "Danh sách giá trị không đổi theo Filter khác": phần còn nhìn thấy được (danh sách và thứ tự giá trị) vẫn không đổi.

## ADDED Requirements

### Requirement: Checkbox giá trị
Hệ thống SHALL hiển thị mỗi giá trị của cột lọc được dưới dạng một checkbox kèm text của giá trị, sắp theo số dòng có giá trị đó, nhiều nhất ở trên. Hệ thống SHALL NOT hiện số dòng cạnh giá trị. Tích checkbox SHALL khớp các dòng có giá trị bằng đúng giá trị đó.

#### Scenario: Tích một giá trị
- **WHEN** người dùng tích `DB` ở cột `module`
- **THEN** chỉ các dòng có `module` là `DB` được liệt kê ở Bottom View

#### Scenario: Không có số
- **WHEN** người dùng mở cột `level` trong mục Filter
- **THEN** mỗi giá trị là một checkbox và text, không có con số nào cạnh nó

#### Scenario: Thứ tự
- **WHEN** cột `level` có `INFO` ở 9 000 dòng và `ERROR` ở 300 dòng
- **THEN** `INFO` đứng trên `ERROR`

### Requirement: Danh sách giá trị không đổi theo Filter khác
Hệ thống SHALL lập danh sách giá trị và thứ tự của chúng cho mỗi cột khi nạp file, và SHALL NOT đổi danh sách hay thứ tự đó khi điều kiện của cột khác được áp.

#### Scenario: Áp Filter không đổi danh sách
- **WHEN** cột `module` liệt kê `API`, `DB`, `AUTH` và người dùng tích `ERROR` ở cột `level`
- **THEN** cột `module` vẫn liệt kê `API`, `DB`, `AUTH` theo đúng thứ tự đó

### Requirement: Cột vượt ngưỡng trong danh sách chọn cột
Danh sách chọn cột để thêm Filter SHALL liệt kê mỗi cột bằng tên, không kèm số đếm. Cột có hơn 1000 giá trị riêng biệt SHALL hiện mờ kèm chữ "too many values", và chọn nó SHALL báo rằng cột có quá nhiều giá trị để lọc thay vì thêm nó.

#### Scenario: Cột lọc được
- **WHEN** người dùng mở "+ Filter by column"
- **THEN** `level` và `module` được liệt kê bằng tên, không có con số

#### Scenario: Cột vượt ngưỡng
- **WHEN** cột `request_id` có hơn 1000 giá trị riêng biệt và người dùng chọn nó
- **THEN** cột không được thêm, và hệ thống báo cột có quá nhiều giá trị để lọc

### Requirement: Mục Filter không hiện số đếm
Mục Filter SHALL NOT hiện số điều kiện đang bật, số dòng qua Filter, hay tổng số dòng. Dòng đầu của mục SHALL ghi "paused" khi Filter đang tạm tắt và SHALL NOT ghi gì khi Filter đang chạy.

#### Scenario: Đang chạy
- **WHEN** Filter có hai điều kiện đang chạy
- **THEN** dòng đầu mục Filter không có chữ hay số nào về điều kiện, và cuối mục không có dòng đếm

#### Scenario: Tạm tắt
- **WHEN** người dùng tạm tắt Filter
- **THEN** dòng đầu mục Filter ghi "paused"

### Requirement: Clear all
Dòng đầu mục Filter SHALL có "Clear all" khi Filter có ít nhất một điều kiện hoặc Time Range khác rỗng. Bấm SHALL bỏ mọi giá trị đã tích và mọi Custom Value, đưa mọi cột về chế độ hiện, xoá Time Range và bỏ trạng thái tạm tắt; các cột đã thêm vào mục SHALL ở lại. Thao tác SHALL NOT hỏi xác nhận và SHALL hoàn tác được bằng Undo. Khi Filter rỗng, "Clear all" SHALL NOT hiện.

#### Scenario: Gỡ hết
- **WHEN** Filter có `level` = `ERROR`, `module` ẩn `HEALTH`, và Time Range từ 10:00, rồi người dùng bấm "Clear all"
- **THEN** Bottom View liệt kê mọi dòng qua Search, hai ô Time Range trống, và mục Filter vẫn có hai cột `level` và `module` không có giá trị nào được tích

#### Scenario: Undo
- **WHEN** người dùng vừa bấm "Clear all" rồi nhấn ⌘Z
- **THEN** ba điều kiện trở lại như trước

#### Scenario: Filter rỗng
- **WHEN** Filter không có điều kiện và Time Range trống
- **THEN** mục Filter không có "Clear all"

### Requirement: Xoá Time Range
Hàng Time Range của mục Filter SHALL có nút × khi ít nhất một trong hai ô Từ và Đến khác rỗng. Bấm SHALL xoá cả hai ô, dù Time Range được gõ hay được đặt bằng cách kéo trên histogram, và SHALL hoàn tác được bằng Undo.

#### Scenario: Xoá
- **WHEN** Time Range là từ 10:00 đến 10:05 và người dùng bấm ×
- **THEN** hai ô trống và Bottom View không còn bị giới hạn theo thời gian

#### Scenario: Đặt từ histogram
- **WHEN** người dùng kéo trên histogram để đặt Time Range rồi bấm × ở mục Filter
- **THEN** Time Range được gỡ

#### Scenario: Ô trống
- **WHEN** cả hai ô Từ và Đến đều trống
- **THEN** hàng Time Range không có nút ×

## MODIFIED Requirements

### Requirement: Tạm tắt Filter
Các điều kiện Filter chỉ sửa được ở section Filter của context sidebar. Ngoài sidebar, status bar SHALL có một chip ghi "Filter" khi Filter có điều kiện đang chạy và "Filter paused" khi đang tạm tắt, không kèm số; bấm chip SHALL mở section Filter; ngoài chip đó SHALL NOT có thanh hay chip nào khác hiện Filter. Header của section Filter SHALL có nút tạm tắt khi Filter khác rỗng. Khi Filter đang tạm tắt, Bottom View SHALL liệt kê mọi dòng như khi Filter rỗng (bảng ở trên vẫn luôn hiện toàn bộ log), nhưng các điều kiện SHALL vẫn còn và hiện gạch ngang. Bấm lại, hoặc sửa bất kỳ điều kiện nào, SHALL bật lại Filter. Trạng thái tạm tắt SHALL NOT được lưu.

#### Scenario: Tạm tắt rồi bật lại
- **WHEN** Filter đang ẩn dòng `DEBUG`, người dùng bấm tạm tắt rồi bấm lại
- **THEN** lúc tạm tắt Bottom View có dòng `DEBUG`, sau khi bấm lại thì `DEBUG` lại bị ẩn khỏi Bottom View

#### Scenario: Không lưu khi tạm tắt
- **WHEN** người dùng tạm tắt Filter rồi đóng và mở lại view
- **THEN** Filter đang bật

#### Scenario: Chip không có số
- **WHEN** Filter có hai điều kiện đang chạy và right dock đang ẩn
- **THEN** status bar có chip ghi "Filter", không kèm con số

### Requirement: Thẻ Filter dạng tóm tắt
Mỗi cột có điều kiện SHALL hiện là một dòng tóm tắt (tên cột, các giá trị, `not` khi ở Hide Mode, nút ×). Bấm vào dòng SHALL mở khối chọn giá trị của cột. Khối này có một ô nhập: gõ chữ thì lọc danh sách giá trị, Enter thêm chữ đã gõ làm Custom Value. Mỗi giá trị SHALL hiện bằng checkbox và text, không kèm số dòng. Ở cuối khối có lựa chọn chuyển giữa hiện và Hide Mode.

#### Scenario: Tìm rồi thêm
- **WHEN** người dùng mở thẻ `module`, gõ `pay` và nhấn Enter
- **THEN** danh sách chỉ còn các giá trị chứa `pay`, và `pay` được thêm làm Custom Value
