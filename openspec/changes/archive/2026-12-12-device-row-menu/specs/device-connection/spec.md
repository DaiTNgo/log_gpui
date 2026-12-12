## ADDED Requirements

### Requirement: Menu chuột phải của dòng Device
Chuột phải lên một Device trong dock Devices SHALL mở menu gồm đúng ba mục, theo thứ tự: "Duplicate", "Copy address" và "Delete Device…". Menu SHALL NOT có mục kết nối, ngắt kết nối hay mở Settings. Chuột phải SHALL NOT mở tab của Device và SHALL NOT kết nối.

"Duplicate" SHALL tạo một Device mới có cùng Connection Type, địa chỉ, user, cách đăng nhập, tags và các cài đặt khác của Device gốc, với tên là tên gốc thêm " copy" (thêm số khi tên đó đã có), rồi mở tab của Device mới ở Device Settings mà không kết nối. Mật khẩu và passphrase đã lưu của Device gốc SHALL NOT được chép sang Device mới.

"Copy address" SHALL chép địa chỉ đầy đủ của Device vào clipboard và báo đã chép.

"Delete Device…" SHALL hỏi lại ngay trên dòng Device, bằng cùng câu hỏi với mục Remove của Device Settings, với nút Delete và Cancel. Delete SHALL xoá Device với cùng kết quả như xoá từ Device Settings: tab của Device đóng nếu đang mở, và Log Space đang đọc Device giữ các dòng đã có. Cancel hoặc Esc SHALL để Device nguyên như cũ.

#### Scenario: Mở menu
- **WHEN** người dùng chuột phải "prod-2" trong dock Devices
- **THEN** menu có "Duplicate", "Copy address" và "Delete Device…", không có Connect, Disconnect hay Settings, và tab "prod-2" không mở

#### Scenario: Duplicate
- **WHEN** người dùng chọn "Duplicate" trên "prod-2" (SSH, `deploy@10.20.4.12:22`, tag "prod")
- **THEN** dock có thêm "prod-2 copy" với cùng địa chỉ, user và tag, tab của nó mở ở Device Settings, và nó chưa kết nối

#### Scenario: Duplicate lần hai
- **WHEN** "prod-2 copy" đã có và người dùng chọn "Duplicate" trên "prod-2" lần nữa
- **THEN** Device mới có tên khác với "prod-2 copy"

#### Scenario: Không chép mật khẩu
- **WHEN** "prod-2" có mật khẩu lưu trong Keychain và người dùng kết nối "prod-2 copy" lần đầu
- **THEN** app hỏi mật khẩu cho "prod-2 copy"

#### Scenario: Copy address
- **WHEN** người dùng chọn "Copy address" trên "prod-2"
- **THEN** clipboard là `deploy@10.20.4.12:22` và status bar báo đã chép

#### Scenario: Delete rồi Cancel
- **WHEN** người dùng chọn "Delete Device…" trên "nas" rồi bấm Cancel
- **THEN** "nas" vẫn còn trong dock

#### Scenario: Delete
- **WHEN** người dùng chọn "Delete Device…" trên "nas" đang mở tab, rồi bấm Delete
- **THEN** "nas" biến khỏi dock và tab của nó đóng

#### Scenario: Device đang được theo dõi
- **WHEN** Live Log Space "api-prod" đang đọc "prod-2" và người dùng xoá "prod-2" từ menu
- **THEN** "api-prod" vẫn còn với các dòng đã có
