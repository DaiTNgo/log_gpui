## ADDED Requirements

### Requirement: Terminal Command chỉ chạy trên SSH và ADB
Một Terminal Command SHALL chỉ chạy được trên Device SSH hoặc ADB. Terminal Command không ghi Connection Type nào SHALL được hiểu là chạy trên SSH và ADB, và SHALL NOT được đưa ra cho Device Serial, Telnet hay Browser, kể cả trong danh sách "Run on". Một Terminal Command chỉ ghi Serial, Telnet hoặc Browser SHALL được báo là không chạy được ở đâu, kèm lý do.

#### Scenario: Lệnh không ghi Connection Type
- **WHEN** Terminal Command `/tail-api` không ghi Connection Type nào, và người dùng double click nó trong dock Commands khi chỉ có "router-old" (Telnet) và "prod-2" (SSH)
- **THEN** lệnh chạy trên "prod-2" mà không hỏi, vì "router-old" không được đưa ra

## MODIFIED Requirements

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
