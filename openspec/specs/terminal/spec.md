# terminal Specification

## Purpose
TBD - created by archiving change terminal-on-device-only. Update Purpose after archive.
## Requirements
### Requirement: Terminal chỉ có ở Live Log Space có Device
Bottom View SHALL có tab Terminal chỉ khi Log Space đang hiện là một Live Log Space đang theo dõi một Device SSH hoặc ADB. Ở Static Log Space, ở Live Log Space trên máy này (file local, Local Command hoặc cả hai), và ở Live Log Space theo một Device Serial, Telnet hoặc Browser, Bottom View SHALL NOT có tab Terminal, ⌃` SHALL NOT mở gì, và Command Palette SHALL NOT liệt kê các lệnh dời Terminal. Khi Terminal đang được đặt ở Left hoặc Right và Log Space đang hiện không có Terminal, nửa đó SHALL NOT được vẽ và phần còn lại SHALL chiếm hết Bottom View; khi quay lại một Log Space có Terminal, Terminal SHALL trở về chỗ đã đặt. Khi Terminal đang ở cửa sổ riêng và Log Space đang hiện không có Terminal, cửa sổ đó SHALL ghi "This Log Space has no Device to run commands on".

#### Scenario: Static Log Space
- **WHEN** người dùng mở `api.log` thành một Static Log Space và mở Bottom View
- **THEN** hàng tab có Focus, Bookmarks và Inspector, không có Terminal

#### Scenario: Live local
- **WHEN** người dùng theo dõi một file local đang ghi
- **THEN** Bottom View không có tab Terminal

#### Scenario: Live trên Device
- **WHEN** người dùng mở Live Log Space "api-prod" theo dõi file trên Device "prod-2"
- **THEN** Bottom View có tab Terminal, và ⌃` mở nó

#### Scenario: Terminal ở Right rồi sang Static
- **WHEN** Terminal đang ở Right trong "api-prod" và người dùng chuyển sang một Static Log Space
- **THEN** Bottom View không chia đôi và không có Terminal

#### Scenario: Quay lại
- **WHEN** sau đó người dùng quay lại "api-prod"
- **THEN** Terminal lại ở Right

#### Scenario: Live trên Device Browser
- **WHEN** người dùng mở Live Log Space "chrome-dev" đọc Browser Console
- **THEN** Bottom View không có tab Terminal, và ⌃` không mở gì

### Requirement: Prompt ghi tên Device
Prompt của Terminal SHALL ghi tên Device mà lệnh sẽ chạy trên đó, ngay trước dấu nhắc. Khi Device đang mất kết nối, tên SHALL được ghi mờ kèm "(offline)".

#### Scenario: Tên Device
- **WHEN** Terminal của Live Log Space theo dõi "prod-2" đang mở
- **THEN** prompt ghi "prod-2 ›"

#### Scenario: Hai Log Space, hai Device
- **WHEN** người dùng chuyển từ Log Space theo dõi "prod-2" sang Log Space theo dõi "stg-1"
- **THEN** prompt ghi "stg-1 ›"

#### Scenario: Mất kết nối
- **WHEN** kết nối tới "prod-2" bị mất
- **THEN** prompt ghi "prod-2 (offline) ›" với tên mờ

### Requirement: Tới dòng log một lệnh gây ra
Dòng kết quả của một lệnh SHALL ghi số dòng mới lệnh gây ra trong Log Space. Khi số đó lớn hơn 0, phần ghi số SHALL bấm được, và bấm SHALL đưa Main View tới dòng đầu tiên lệnh gây ra mà còn được giữ, đặt nó làm dòng hiện tại. Khi không dòng nào còn được giữ, hệ thống SHALL báo "Those lines are no longer held" và SHALL NOT đổi dòng hiện tại. "0 new lines" SHALL NOT bấm được.

#### Scenario: Bấm số dòng
- **WHEN** dòng kết quả ghi "12 new lines in api-prod" và người dùng bấm vào đó
- **THEN** Main View cuộn tới dòng đầu tiên trong 12 dòng đó, và Inspector hiện nó

#### Scenario: Không có dòng mới
- **WHEN** dòng kết quả ghi "0 new lines in api-prod"
- **THEN** phần đó không bấm được

#### Scenario: Dòng đã rời Live Window
- **WHEN** cả 12 dòng đã rời Live Window và người dùng bấm "12 new lines"
- **THEN** status bar báo "Those lines are no longer held", và dòng hiện tại không đổi

### Requirement: Chip lệnh đã ghim
Bấm một chip lệnh đã ghim SHALL chạy lệnh đó, hoặc điền tên lệnh vào prompt khi lệnh cần tham số. Chuột phải lên chip SHALL mở menu "Run", "Edit…" và "Unpin", và SHALL NOT tự bỏ ghim. "Edit…" SHALL mở Commands dock ở lệnh đó.

#### Scenario: Chuột phải
- **WHEN** người dùng chuột phải lên chip "restart api"
- **THEN** menu có "Run", "Edit…" và "Unpin", và chip vẫn còn

#### Scenario: Unpin
- **WHEN** người dùng chọn "Unpin" trong menu đó
- **THEN** chip "restart api" biến khỏi hàng chip, và lệnh vẫn có trong danh sách `/`

#### Scenario: Edit
- **WHEN** người dùng chọn "Edit…" trên chip của một lệnh của Project
- **THEN** Commands dock mở ở lệnh đó

### Requirement: Menu của vùng kết quả
Chuột phải trong vùng kết quả của Terminal SHALL mở menu gồm "Copy" khi đang có text được bôi, "Copy all" và "Clear". "Copy all" SHALL chép mọi dòng của console. "Clear" SHALL làm trống console như `/clear`.

#### Scenario: Copy all
- **WHEN** console có một lệnh và ba dòng kết quả, và người dùng chọn "Copy all"
- **THEN** clipboard chứa bốn dòng đó theo thứ tự

#### Scenario: Không có vùng chọn
- **WHEN** người dùng chuột phải vùng kết quả mà không bôi text nào
- **THEN** menu có "Copy all" và "Clear", không có "Copy"

#### Scenario: Clear
- **WHEN** người dùng chọn "Clear"
- **THEN** console trống

### Requirement: Lịch sử dòng đã gõ chỉ trong phiên
↑ và ↓ trong prompt, khi danh sách lệnh không mở, SHALL đi qua các dòng đã gõ trong lần chạy app này. Hệ thống SHALL NOT ghi các dòng đã gõ ra file và SHALL NOT đưa chúng vào Search History.

#### Scenario: Trong phiên
- **WHEN** người dùng đã chạy `!uptime` rồi nhấn ↑ trong prompt rỗng
- **THEN** prompt ghi `!uptime`

#### Scenario: Sau khi mở lại app
- **WHEN** người dùng thoát app, mở lại, rồi nhấn ↑ trong prompt rỗng
- **THEN** prompt vẫn rỗng

### Requirement: Terminal Command chỉ chạy trên SSH và ADB
Một Terminal Command SHALL chỉ chạy được trên Device SSH hoặc ADB. Terminal Command không ghi Connection Type nào SHALL được hiểu là chạy trên SSH và ADB, và SHALL NOT được đưa ra cho Device Serial, Telnet hay Browser, kể cả trong danh sách "Run on". Một Terminal Command chỉ ghi Serial, Telnet hoặc Browser SHALL được báo là không chạy được ở đâu, kèm lý do.

#### Scenario: Lệnh không ghi Connection Type
- **WHEN** Terminal Command `/tail-api` không ghi Connection Type nào, và người dùng double click nó trong dock Commands khi chỉ có "router-old" (Telnet) và "prod-2" (SSH)
- **THEN** lệnh chạy trên "prod-2" mà không hỏi, vì "router-old" không được đưa ra
