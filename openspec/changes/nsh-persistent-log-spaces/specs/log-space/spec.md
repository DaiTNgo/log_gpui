## MODIFIED Requirements

### Requirement: Xóa Log Space
Hệ thống SHALL xóa Log Space bằng "Remove Log Space" trong menu chuột phải của nó trên sidebar hoặc trong Command Palette, mà SHALL NOT hỏi xác nhận. Status bar SHALL hiện ngay "Removed the Log Space <tên> — the files stay where they are" kèm "Undo ⌘Z", và ⌘Z SHALL đưa Log Space về như trước, cùng các tab, File View và Bookmark của nó. Xóa Log Space SHALL đóng mọi tab và File View của nó. Xóa Log Space SHALL NOT đụng tới file trên đĩa hay trên server. Nút ✕ của tab SHALL NOT xóa Log Space.

#### Scenario: Xóa Static
- **WHEN** người dùng chọn "Remove Log Space" trên Static Log Space "Payment"
- **THEN** "Payment" và các tab của nó biến mất mà không có hộp thoại nào, status bar hiện thông báo có Undo, và file log trên đĩa vẫn còn

#### Scenario: Undo
- **WHEN** người dùng Remove "Payment" đang có tab "Payment" và File View `api.log`, rồi nhấn ⌘Z
- **THEN** "Payment" quay lại sidebar đúng chỗ cũ, với tab "Payment", File View `api.log` và các Bookmark của nó

### Requirement: Sidebar Log Space
Hệ thống SHALL hiện mỗi Log Space trên sidebar thành một dòng có chevron để mở danh sách file, cùng biểu tượng phân biệt Static và Live. Log Space không có tab nào đang mở SHALL hiện tên mờ hơn; Live Log Space đang kết nối SHALL có một chấm xanh. Bấm tên Log Space SHALL mở tab của nó, hoặc kích hoạt tab đã có; bấm tên file SHALL mở File View của file đó. Log Space SHALL được xếp theo lúc tạo, mới nhất ở dưới, và người dùng SHALL kéo thả được để đổi thứ tự; thứ tự đó SHALL được giữ qua lần khởi động.

#### Scenario: Mở danh sách file
- **WHEN** người dùng bấm chevron của "Payment"
- **THEN** các file của "Payment" hiện bên dưới theo thứ tự file của Log Space

#### Scenario: Log Space chưa mở
- **WHEN** "Payment" có tab đang mở và "Auth" không có tab nào
- **THEN** "Auth" hiện tên mờ hơn "Payment", và bấm "Auth" mở tab "Auth"

#### Scenario: Kéo thả
- **WHEN** sidebar có "Payment" rồi "Auth", người dùng kéo "Auth" lên trên "Payment", rồi khởi động lại app
- **THEN** sidebar có "Auth" trước "Payment"

### Requirement: Tab theo view
Hệ thống SHALL mở mỗi Log Space và mỗi File View trong một tab riêng. Mở một Log Space hoặc File View đã có tab SHALL kích hoạt tab đó thay vì mở tab mới. Đóng tab bằng ✕, ⌘W hoặc "Close Tab" SHALL chỉ đóng tab, và Log Space SHALL vẫn còn.

#### Scenario: Mở lại
- **WHEN** tab "Payment" đang mở và người dùng bấm "Payment" trên sidebar
- **THEN** tab "Payment" được kích hoạt và số tab không đổi

#### Scenario: Log Space và File View là hai tab
- **WHEN** tab "Payment" đang mở và người dùng bấm `api.log` của "Payment"
- **THEN** một tab mới cho File View `api.log` được mở

#### Scenario: Đóng File View
- **WHEN** tab "Payment" và File View `api.log` đang mở, và người dùng đóng File View `api.log`
- **THEN** tab "Payment" vẫn mở và `api.log` vẫn thuộc "Payment"

### Requirement: Thả file vào cửa sổ tạo Static Log Space
Khi không có dialog nào đang mở, thả file hoặc thư mục vào cửa sổ SHALL tạo ngay một Static Log Space chứa mọi file đã thả, theo cùng quy tắc nhận file như dialog, mà SHALL NOT mở dialog New Log Space.
- Nếu đã có một Static Log Space chứa đúng các file đó (không thêm, không thiếu, không kể thứ tự), hệ thống SHALL mở Log Space đó thay vì tạo mới, và status bar SHALL hiện "Opened the existing Log Space <tên>" kèm "Make a new one". Bấm "Make a new one" SHALL tạo Log Space mới như khi chưa có. Quy tắc này cũng SHALL áp dụng khi mở file bằng Open picker vào một Log Space mới, và khi mở file từ dòng lệnh.
- Tên SHALL là tên gợi ý theo file đầu tiên, thêm số khi trùng.
- Archive SHALL được đọc xong rồi mới tạo Log Space. Trong lúc đọc, status bar SHALL hiện "Reading archive…".
- Nếu không có file nào, hoặc có ít nhất một file không thêm được (không phải text, quá lớn, không đọc được, Archive không có file text), hệ thống SHALL NOT tạo Log Space. Thay vào đó, hệ thống SHALL mở dialog New Log Space ở nấc `Static` với danh sách đã thả và lỗi của từng file.
- Khi đang có dialog khác mở, thả file SHALL bị bỏ qua.

#### Scenario: Thả một file
- **WHEN** không có dialog nào mở và người dùng thả `api.log` vào cửa sổ
- **THEN** Static Log Space "api" chứa `api.log` được tạo, được mở, và không có dialog nào hiện ra

#### Scenario: Thả nhiều file
- **WHEN** Project đã có Log Space "api" chỉ chứa `api.log`, và người dùng thả `api.log` cùng `worker.log`
- **THEN** một Static Log Space "api 2" chứa cả hai file được tạo

#### Scenario: Thả lại đúng các file đã có
- **WHEN** Static Log Space "payments" chứa `api.log` và `worker.log`, và người dùng thả `worker.log` cùng `api.log`
- **THEN** "payments" được mở, không có Log Space mới, và status bar hiện "Opened the existing Log Space payments" kèm "Make a new one"

#### Scenario: Thả Archive
- **WHEN** người dùng thả `logs.tar.gz` chứa `a.log` và `b.log`
- **THEN** status bar hiện "Reading archive…" trong lúc đọc, rồi một Static Log Space chứa hai Archive Entry đó được tạo

#### Scenario: Có file không dùng được
- **WHEN** người dùng thả `api.log` cùng `core.dump` có byte NUL
- **THEN** không Log Space nào được tạo, và dialog New Log Space mở ở nấc `Static` với `api.log` và `core.dump` kèm cảnh báo "Not a text file"
