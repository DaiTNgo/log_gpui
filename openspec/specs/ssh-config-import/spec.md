# ssh-config-import Specification

## Purpose
Đưa Device từ `~/.ssh/config` vào app bằng một lần import rõ ràng (luật L16: Config Is Imported, Not Followed). App không đi theo file khi kết nối; nó chỉ mời import khi file có host chưa lưu.

## Requirements
### Requirement: Import Device từ ~/.ssh/config
Hệ thống SHALL cho người dùng mở "Import from ~/.ssh/config…" từ menu ▾ cạnh nút "Add Device" của dock Devices, hoặc từ Lời mời Import. Hệ thống SHALL đọc `~/.ssh/config` (kèm các file được `Include`) đúng một lần khi mở dialog, và liệt kê mỗi `Host` có tên cụ thể thành một dòng có ô tích, kèm địa chỉ, port, user, cách đăng nhập và Jump Server sẽ được tạo. Chỉ các dòng được tích SHALL được lưu thành Device khi người dùng bấm "Import". Ngoài lúc mở dialog, hệ thống SHALL chỉ đọc `~/.ssh/config` để đếm host chưa lưu cho Lời mời Import (xem requirement dưới), và SHALL NOT đọc nó khi kết nối.

#### Scenario: Import hai host
- **WHEN** `~/.ssh/config` có `Host web1` (HostName 10.0.0.5, User deploy, IdentityFile ~/.ssh/id_ed25519) và `Host db` (HostName 10.0.1.9, Port 2222), người dùng tích cả hai và bấm "Import"
- **THEN** danh sách Device có "web1" (`deploy@10.0.0.5:22`, key `~/.ssh/id_ed25519`) và "db" (`10.0.1.9:2222`)

#### Scenario: Sửa config sau khi import
- **WHEN** người dùng đã import "web1" rồi đổi HostName của `Host web1` trong `~/.ssh/config` mà không bấm Refresh
- **THEN** "web1" trong app vẫn kết nối tới địa chỉ cũ

#### Scenario: Không có file config
- **WHEN** `~/.ssh/config` không tồn tại
- **THEN** dialog báo "No ~/.ssh/config found" và không có gì được tạo

### Requirement: Lời mời Import khi có host chưa lưu
Khi dock Devices mở và `~/.ssh/config` (kèm các file được `Include`) có ít nhất một `Host` có tên cụ thể chưa ứng với Device nào trong app, hệ thống SHALL hiện ở đầu dock một dòng mời: "Found N hosts in ~/.ssh/config that are not saved yet", với nút "Import N hosts", nút "Choose…" và nút ×. "Choose…" SHALL mở dialog Import như bình thường. "Import N hosts" SHALL import các host đó với lựa chọn mặc định của dialog (dòng bị bỏ tích sẵn, như trùng tên hoặc có `ProxyCommand`, SHALL NOT được import). Bấm × SHALL ẩn lời mời mà không import gì; lời mời SHALL NOT hiện lại cho tới khi file có thêm host mới chưa lưu. Một host ứng với Device đã có khi Device đó được import từ chính alias này. Lời mời SHALL NOT tự import, và SHALL NOT sửa Device đã có.

#### Scenario: Có host mới
- **WHEN** `~/.ssh/config` có `Host web1`, `Host db` và app chưa có Device nào import từ hai alias này
- **THEN** đầu dock Devices hiện "Found 2 hosts in ~/.ssh/config that are not saved yet"

#### Scenario: Bỏ qua lời mời
- **WHEN** người dùng bấm × trên lời mời
- **THEN** lời mời biến mất, không Device nào được tạo, và "Import from ~/.ssh/config…" vẫn có trong menu ▾

#### Scenario: Không có gì mới
- **WHEN** mọi `Host` có tên cụ thể trong `~/.ssh/config` đã được import
- **THEN** dock Devices không hiện lời mời

### Requirement: Ánh xạ trường của ~/.ssh/config
Hệ thống SHALL lấy giá trị theo luật của OpenSSH: với mỗi trường, giá trị đầu tiên gặp trong các khối `Host` khớp với alias (kể cả `Host *` và pattern) là giá trị dùng. Hệ thống SHALL ánh xạ: alias → tên Device; `HostName` → địa chỉ (mặc định là alias, `%h` thay bằng alias); `User` → user (mặc định là user đăng nhập máy); `Port` → port (mặc định 22); `IdentityFile` → đăng nhập bằng key với file đầu tiên tồn tại; `IdentityAgent` → đăng nhập bằng Agent với socket đó; không có `IdentityFile` và `IdentityAgent` → đăng nhập bằng Agent với `SSH_AUTH_SOCK`. `~` trong đường dẫn SHALL được mở rộng thành thư mục home.

#### Scenario: Giá trị từ Host *
- **WHEN** config có `Host *` với `User ops` ở cuối file và `Host web1` không có `User`
- **THEN** Device "web1" được import với user `ops`

#### Scenario: 1Password agent
- **WHEN** `Host web1` có `IdentityAgent "~/Library/Group Containers/2BUA8C4S2C.com.1password/t/agent.sock"`
- **THEN** "web1" được import với cách đăng nhập Agent dùng đúng socket đó

#### Scenario: IdentityFile không tồn tại
- **WHEN** `Host web1` chỉ có `IdentityFile ~/.ssh/missing_key` và file đó không có trên máy
- **THEN** dòng "web1" hiện cảnh báo "Key file not found" và vẫn import được, với cách đăng nhập Agent

### Requirement: ProxyJump thành Jump Server
Hệ thống SHALL chuyển `ProxyJump` thành chuỗi Jump Server. Mỗi tầng trong `ProxyJump` (dạng `[user@]host[:port]`, nhiều tầng cách nhau bằng dấu phẩy) SHALL dùng Device ứng với alias cùng tên nếu có trong config hoặc đã có trong app, nếu không thì SHALL tạo thêm một Device cho tầng đó. Chuỗi vượt 4 Jump Server hoặc có vòng lặp SHALL bị đánh dấu lỗi và SHALL NOT được import. `ProxyJump none` SHALL nghĩa là không có Jump Server.

#### Scenario: Qua bastion
- **WHEN** `Host db` có `ProxyJump bastion` và config có `Host bastion`
- **THEN** import "db" tạo cả "bastion" (nếu chưa có) và "db" dùng Jump Server "bastion"

#### Scenario: Nhiều tầng không có alias
- **WHEN** `Host db` có `ProxyJump ops@gw1.example.com,gw2:2200`
- **THEN** hệ thống tạo Device cho `ops@gw1.example.com` và `gw2:2200`, và chuỗi của "db" là gw1 → gw2 → db

### Requirement: Dòng không hỗ trợ được báo rõ
Hệ thống SHALL bỏ qua và liệt kê trong dialog import: `Host` chỉ có pattern (chứa `*`, `?` hoặc `!`), khối `Match`, và các tuỳ chọn ngoài danh sách ánh xạ có ảnh hưởng tới việc kết nối (như `ProxyCommand`, `LocalForward`, `CertificateFile`). Một `Host` có `ProxyCommand` SHALL được hiện nhưng không tích sẵn, kèm cảnh báo "ProxyCommand is not supported".

#### Scenario: ProxyCommand
- **WHEN** `Host legacy` có `ProxyCommand ssh -W %h:%p gw`
- **THEN** dòng "legacy" không được tích sẵn và hiện "ProxyCommand is not supported"

#### Scenario: Khối Match
- **WHEN** config có khối `Match host *.corp exec "..."`
- **THEN** phần "Skipped" của dialog liệt kê khối đó, và không Device nào nhận giá trị từ khối đó

### Requirement: Trùng tên khi import
Khi alias trùng tên một Device đã có mà Device đó không được import từ chính alias này, hệ thống SHALL đánh dấu dòng là trùng, bỏ tích sẵn, và SHALL cho người dùng sửa tên ngay trên dòng trước khi import. Hệ thống SHALL NOT ghi đè một Device có sẵn bằng import.

#### Scenario: Tên đã dùng
- **WHEN** app đã có Device "web1" tạo bằng tay và config có `Host web1`
- **THEN** dòng "web1" hiện "Name already used", không tích sẵn, và người dùng đổi tên thành "web1-cfg" thì import được

### Requirement: Refresh từ ~/.ssh/config
Hệ thống SHALL ghi nhớ alias nguồn của mỗi Device đã import. "Refresh from ~/.ssh/config" SHALL đọc lại file và hiện, cho từng Device đã import, các trường khác nhau giữa app và config, để người dùng tích những thay đổi muốn áp dụng; alias mới SHALL hiện như lần import đầu. Device có alias không còn trong config SHALL được đánh dấu "No longer in ~/.ssh/config" và SHALL NOT bị xoá. Áp dụng thay đổi cho Device đang kết nối SHALL theo yêu cầu "Sửa Device khi đang kết nối".

#### Scenario: Đổi port trong config
- **WHEN** "db" được import với port 22, config đổi thành `Port 2222` và người dùng bấm Refresh
- **THEN** dialog hiện "db: port 22 → 2222" có ô tích, và chỉ khi tích rồi bấm Apply thì "db" mới đổi port

#### Scenario: Alias bị xoá khỏi config
- **WHEN** `Host old` bị xoá khỏi config và người dùng bấm Refresh
- **THEN** Device "old" vẫn còn và hiện "No longer in ~/.ssh/config"

### Requirement: Gắn tag khi import
Dialog import SHALL có ô "Tags" tuỳ chọn; mọi Device được tạo trong lần import đó SHALL mang các tag này. Import SHALL NOT tạo nhóm hay thư mục nào: Device mới nằm trong danh sách Devices phẳng, xếp theo tên.

#### Scenario: Import với tag
- **WHEN** người dùng gõ "prod" vào ô Tags và import "web1", "db"
- **THEN** "web1" và "db" nằm trong danh sách Devices theo thứ tự tên, mang tag "prod", và gõ "prod" vào ô lọc thì thấy cả hai
