## ADDED Requirements

### Requirement: Highlight Rule thuộc Log Space
Mỗi Log Space SHALL có danh sách Highlight Rule của riêng nó, theo một Highlight Template hoặc của riêng nó (spec `highlight-template`), tự lưu và khôi phục khi khởi động lại. Rule của một Log Space SHALL NOT tô Log Space khác. Mỗi rule SHALL có công tắc bật/tắt; tắt rule SHALL giữ rule trong danh sách nhưng không tô, và trạng thái bật/tắt SHALL là của Log Space.

#### Scenario: Log Space khác không bị tô
- **WHEN** Log Space "Payment" có danh sách riêng với rule `module` = `DB`, và người dùng mở Log Space "Auth" cùng Project có danh sách riêng trống
- **THEN** các hàng `DB` trong "Auth" không được tô

#### Scenario: Tắt rule
- **WHEN** người dùng tắt rule `module` = `DB` trong "Payment"
- **THEN** các hàng `DB` của "Payment" không còn được tô và rule vẫn nằm trong danh sách

#### Scenario: Qua lần khởi động
- **WHEN** "Payment" có rule `module` = `DB` đang tắt, người dùng thoát rồi mở lại app
- **THEN** "Payment" có rule đó, vẫn tắt

### Requirement: Copy và paste Highlight Rule
Menu chuột phải trên một rule, hay trên các rule đang chọn, SHALL có "Copy"; menu chuột phải trên mục Highlights SHALL có "Copy tất cả", "Paste" và "Paste thay thế toàn bộ". Copy SHALL ghi vào clipboard dạng chữ, mỗi rule một dòng: màu (tên màu của Highlight Palette hoặc `#RRGGBB`), một khoảng trắng, rồi điều kiện viết như ô New rule; Copy SHALL NOT ghi trạng thái bật/tắt. Paste SHALL đọc chữ đó, kể cả chữ dán từ ngoài app, thêm các rule đọc được vào cuối danh sách, đều bật. Rule có điều kiện trùng một rule đang có SHALL NOT được thêm lần nữa mà SHALL đổi rule đang có sang màu được dán. Dòng không đọc được SHALL bị bỏ, và mục SHALL ghi số dòng bị bỏ. "Paste thay thế toàn bộ" SHALL thay cả danh sách bằng các rule được dán. Paste SHALL Undo được và SHALL là một việc sửa theo spec `highlight-template`.

#### Scenario: Copy sang Log Space khác format
- **WHEN** người dùng Copy tất cả ở Log Space logcat có `tag = ANR`, rồi Paste ở Log Space nginx
- **THEN** Log Space nginx có rule `tag = ANR` ở cuối danh sách, hiện mờ vì nginx không có cột `tag`

#### Scenario: Điều kiện trùng
- **WHEN** Log Space có `LEVEL = ERROR` đỏ và người dùng paste dòng `blue LEVEL = ERROR`
- **THEN** danh sách vẫn có một rule `LEVEL = ERROR`, giờ màu xanh

#### Scenario: Dòng hỏng
- **WHEN** người dùng paste ba dòng mà một dòng không có điều kiện
- **THEN** hai rule được thêm và mục ghi một dòng bị bỏ

### Requirement: Highlight Rule của Agent Tab
Mỗi Agent Tab SHALL có danh sách Highlight Rule riêng, lúc mở giống Log Space của người dùng: theo cùng Template nếu Log Space đang theo một Template, hoặc là bản chép danh sách riêng của Log Space. Agent sửa danh sách trong Agent Tab SHALL chỉ đổi Agent Tab đó, theo cùng cách sửa khỏi Template, và SHALL NOT đổi Template. "Apply to my view" SHALL chép cả trạng thái Highlight của Agent Tab sang Log Space của người dùng: theo Template đó, hoặc danh sách riêng đó; Undo SHALL trả lại như trước. Lời gọi `highlight.add_rule`, `highlight.edit_rule`, `highlight.remove_rule` với đích `user` SHALL sửa danh sách của Log Space của người dùng và SHALL được báo trên status bar.

#### Scenario: Agent thêm rule trong Agent Tab
- **WHEN** Log Space "api-prod" của người dùng theo "Default", và agent thêm rule `status = 500` trong Agent Tab của nó trên "api-prod"
- **THEN** Agent Tab là "Default ●" có rule đó, còn tab của người dùng và "Default" không đổi

#### Scenario: Apply to my view
- **WHEN** người dùng bấm "Apply to my view" trên Agent Tab đó
- **THEN** "api-prod" của người dùng là "Default ●" có `status = 500`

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
- **WHEN** Log Space có danh sách riêng với rule `MODULE = DB` và người dùng đổi Log Format của nó sang một format không có cột MODULE
- **THEN** rule hiện mờ trong mục Highlights, và không hàng nào được tô bởi nó

## REMOVED Requirements

### Requirement: Highlight Rule thuộc Project
**Reason**: Highlight Rule chuyển sang từng Log Space và theo Highlight Template theo Log Format (ADR-0030), để Log Space khác format không trộn rule và cùng format vẫn tách được bộ riêng.
**Migration**: Mỗi Log Space nhận một bản riêng của danh sách Project; Project không có Log Space thì danh sách thành Template dưới Auto-detect (spec `highlight-template`, "Chuyển dữ liệu từ Highlight Rule của Project"). Thay bằng "Highlight Rule thuộc Log Space".
