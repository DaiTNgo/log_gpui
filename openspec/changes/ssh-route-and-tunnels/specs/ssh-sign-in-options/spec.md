## ADDED Requirements

### Requirement: Chọn agent và key khi đăng nhập bằng ssh-agent
Khi Sign in là "ssh-agent", form SHALL có lựa chọn "Agent" theo hệ điều hành: macOS "System", "1Password", "Secretive", "Other socket…"; Linux "System", "1Password", "Other socket…"; Windows "System", "1Password", "Pageant". "Other socket…" SHALL mở một ô đường dẫn. Form SHALL có ô tuỳ chọn "Use only this key" nhận đường dẫn file `.pub` (có Browse… mở ở `~/.ssh`) hoặc fingerprint `SHA256:…`; để trống nghĩa là thử mọi key của agent. Test và kết nối SHALL dùng đúng agent và key đã chọn.

#### Scenario: Chọn Secretive
- **WHEN** trên macOS người dùng chọn Agent "Secretive" cho "web1" và bấm Save
- **THEN** "web1" đăng nhập qua socket của Secretive ở lần kết nối sau

#### Scenario: Chỉ một key
- **WHEN** "Use only this key" là `~/.ssh/work.pub` và agent có ba key
- **THEN** kết nối chỉ thử key ứng với `~/.ssh/work.pub`

#### Scenario: Lựa chọn theo hệ điều hành
- **WHEN** người dùng mở lựa chọn Agent trên Windows
- **THEN** danh sách có "Pageant" và không có "Secretive"

### Requirement: Keepalive trên form
Form của SSH Device SHALL có section "Connection" với "Keepalive every [N] s" (5–300, mặc định như hiện nay) và "Lost after [N] missed" (1–10). Giá trị ngoài khoảng SHALL làm Save bị từ chối với khoảng cho phép. Dưới hai ô SHALL có dòng cho biết sau bao lâu một kết nối im lặng bị coi là mất (N giây × số lần).

#### Scenario: Đổi keepalive
- **WHEN** người dùng đặt "Keepalive every" 15 và "Lost after" 4 cho "web1" và bấm Save
- **THEN** "web1" gửi keepalive mỗi 15 giây, coi là mất kết nối sau 4 lần không trả lời, và form hiện "A silent connection counts as lost after 60 s"

#### Scenario: Ngoài khoảng
- **WHEN** người dùng nhập "Keepalive every" 2
- **THEN** Save bị từ chối với "Keepalive must be 5–300 s"

### Requirement: Save giữ những gì form không hiện
Save một SSH Device SHALL chỉ ghi các trường form cho sửa (tên, host, user, port, cách đăng nhập kèm agent và key, câu hỏi sau đăng nhập, keepalive, Route, Port forwards, tag) và SHALL giữ nguyên mọi trường khác của Device đã lưu, gồm nguồn import và việc nhớ secret. Mở rồi Save một Device không sửa gì SHALL để Device đó y như trước.

#### Scenario: Agent từ import được giữ
- **WHEN** "web1" được import với `IdentityAgent` của 1Password, người dùng mở form, đổi tag rồi bấm Save
- **THEN** "web1" vẫn đăng nhập qua agent 1Password

#### Scenario: Save không sửa gì
- **WHEN** người dùng mở form của một SSH Device bất kỳ và bấm Save mà không sửa gì
- **THEN** mọi giá trị đã lưu của Device đó không đổi
