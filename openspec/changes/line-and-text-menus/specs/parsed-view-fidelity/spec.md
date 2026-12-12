## ADDED Requirements

### Requirement: Chọn text trong một ô
Hệ thống SHALL cho kéo chuột để chọn text trong một ô của một hàng, ở Parsed View và Bottom View, với mọi cột: TIMESTAMP, SOURCE, Log Name, LEVEL, MODULE, cột từ Log Format, Detected Field và MESSAGE. Vùng chọn text SHALL NOT đi ra ngoài ô nơi nó bắt đầu, sang ô khác hay hàng khác. Ô của Continuation Line chỉ hiện `_` SHALL NOT chọn được. Bấm mà không kéo SHALL đặt hàng đó làm dòng hiện tại và SHALL NOT tạo vùng chọn text. Chọn nhiều dòng SHALL chỉ làm được bằng Line Selection ở Gutter.

#### Scenario: Chọn trong ô TIMESTAMP
- **WHEN** người dùng kéo qua toàn bộ text của ô TIMESTAMP ở hàng 7
- **THEN** text của ô đó được tô vùng chọn, và ⌘C chép đúng timestamp như trong file

#### Scenario: Kéo ra khỏi ô
- **WHEN** người dùng bắt đầu kéo ở giữa ô MESSAGE của hàng 3 và thả ở hàng 5
- **THEN** vùng chọn dừng ở cuối ô MESSAGE của hàng 3, và hàng 4, hàng 5 không có gì được chọn

#### Scenario: Bấm không kéo
- **WHEN** người dùng bấm một lần vào ô LEVEL của hàng 9
- **THEN** hàng 9 là dòng hiện tại và không có vùng chọn text

#### Scenario: Ô của Continuation Line
- **WHEN** người dùng kéo trên ô LEVEL của một Continuation Line đang hiện `_`
- **THEN** không có vùng chọn text nào được tạo

## MODIFIED Requirements

### Requirement: Chép vùng chọn ra text gốc
Khi người dùng bấm ⌘C, hệ thống SHALL chép vào clipboard đúng text lưu trong file: text đã chọn khi có vùng chọn text; nếu không, text lưu của các dòng trong Line Selection, mỗi dòng một dòng, kèm Continuation Line của chúng. Dòng không thuộc Line Selection SHALL NOT được chép, kể cả khi nằm giữa hai dòng được chọn.

#### Scenario: Chép nhiều hàng
- **WHEN** người dùng chọn hàng 4 và hàng 5 ở Gutter rồi bấm ⌘C
- **THEN** clipboard chứa đúng hai dòng 4 và 5 như trong file

#### Scenario: Dòng ở giữa không được chọn
- **WHEN** người dùng ⌘-click hàng 3 và hàng 7 ở Gutter rồi bấm ⌘C
- **THEN** clipboard chứa dòng 3 và dòng 7, không chứa dòng 4 tới 6

#### Scenario: Vùng chọn text thắng Line Selection
- **WHEN** hàng 4 và 5 đang chọn ở Gutter, người dùng bôi `timeout` trong ô MESSAGE của hàng 9 rồi bấm ⌘C
- **THEN** clipboard chứa `timeout`

## REMOVED Requirements

### Requirement: Chọn text qua nhiều ô và nhiều hàng
**Reason**: Chỉ còn hai kiểu chọn: nguyên dòng ở Gutter và text trong một ô của một dòng. Vùng chọn từ giữa dòng này tới giữa dòng khác không dùng được cho Bookmark, Marker hay Δt, và thêm một trạng thái menu.
**Migration**: Chọn nguyên dòng bằng Line Selection ở Gutter; cần chép một phần của một dòng và các Continuation Line của nó thì chọn text trong Inspector.
