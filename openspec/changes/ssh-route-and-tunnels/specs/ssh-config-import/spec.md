## MODIFIED Requirements

### Requirement: Ánh xạ trường của ~/.ssh/config
Hệ thống SHALL lấy giá trị theo luật của OpenSSH: với mỗi trường, giá trị đầu tiên gặp trong các khối `Host` khớp với alias (kể cả `Host *` và pattern) là giá trị dùng. Hệ thống SHALL ánh xạ: alias → tên Device; `HostName` → địa chỉ (mặc định là alias, `%h` thay bằng alias); `User` → user (mặc định là user đăng nhập máy); `Port` → port (mặc định 22); `IdentityFile` → đăng nhập bằng key với file đầu tiên tồn tại; `IdentityAgent` → đăng nhập bằng Agent với socket đó; không có `IdentityFile` và `IdentityAgent` → đăng nhập bằng Agent với `SSH_AUTH_SOCK`; `ProxyCommand` → Route "Proxy command" với đúng lệnh đó (`ProxyCommand none` → Direct; khi có cả `ProxyJump` và `ProxyCommand`, cái xuất hiện trước trong file thắng, như OpenSSH); `ServerAliveInterval` → "Keepalive every" (kẹp vào 5–300, `0` thành mặc định, kèm ghi chú trên dòng); `ServerAliveCountMax` → "Lost after" (kẹp vào 1–10); mỗi `LocalForward`, `RemoteForward`, `DynamicForward` → một quy tắc Port Forward cùng loại, đang tắt. `~` trong đường dẫn SHALL được mở rộng thành thư mục home.

#### Scenario: Giá trị từ Host *
- **WHEN** config có `Host *` với `User ops` ở cuối file và `Host web1` không có `User`
- **THEN** Device "web1" được import với user `ops`

#### Scenario: 1Password agent
- **WHEN** `Host web1` có `IdentityAgent "~/Library/Group Containers/2BUA8C4S2C.com.1password/t/agent.sock"`
- **THEN** "web1" được import với cách đăng nhập Agent dùng đúng socket đó

#### Scenario: IdentityFile không tồn tại
- **WHEN** `Host web1` chỉ có `IdentityFile ~/.ssh/missing_key` và file đó không có trên máy
- **THEN** dòng "web1" hiện cảnh báo "Key file not found" và vẫn import được, với cách đăng nhập Agent

#### Scenario: Keepalive và forward
- **WHEN** `Host web1` có `ServerAliveInterval 20`, `ServerAliveCountMax 5` và `LocalForward 8080 db.internal:5432`
- **THEN** "web1" được import với keepalive 20 giây, mất sau 5 lần, và quy tắc "L 127.0.0.1:8080 → db.internal:5432" đang tắt

### Requirement: Dòng không hỗ trợ được báo rõ
Hệ thống SHALL bỏ qua và liệt kê trong dialog import: `Host` chỉ có pattern (chứa `*`, `?` hoặc `!`), khối `Match`, và các tuỳ chọn ngoài danh sách ánh xạ có ảnh hưởng tới việc kết nối (như `ForwardX11`, `ForwardAgent`, `CertificateFile`, `ProxyUseFdpass`). Một `Host` có `ProxyCommand` SHALL được hiện nhưng không tích sẵn, kèm dòng "Runs on this computer: <lệnh>"; chỉ khi người dùng tích dòng đó thì Device mới được import với Proxy command.

#### Scenario: ProxyCommand
- **WHEN** `Host legacy` có `ProxyCommand ssh -W %h:%p gw`
- **THEN** dòng "legacy" không được tích sẵn và hiện "Runs on this computer: ssh -W %h:%p gw"

#### Scenario: Tích dòng có ProxyCommand
- **WHEN** người dùng tích dòng "legacy" và bấm "Import"
- **THEN** Device "legacy" được tạo với Route "Proxy command" `ssh -W %h:%p gw`

#### Scenario: Khối Match
- **WHEN** config có khối `Match host *.corp exec "..."`
- **THEN** phần "Skipped" của dialog liệt kê khối đó, và không Device nào nhận giá trị từ khối đó
