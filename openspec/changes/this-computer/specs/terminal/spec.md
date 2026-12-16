## MODIFIED Requirements

### Requirement: Terminal chỉ có ở Live Log Space có Device
Bottom View SHALL có tab Terminal chỉ khi Log Space đang hiện là một Live Log Space đang theo dõi một Device SSH hoặc ADB. Ở Static Log Space, ở Live Log Space chỉ có file local trên máy này (app không chạy lệnh nào trên máy này), và ở Live Log Space theo một Device Serial, Telnet hoặc Browser, Bottom View SHALL NOT có tab Terminal, ⌃` SHALL NOT mở gì, và Command Palette SHALL NOT liệt kê các lệnh dời Terminal. Khi Terminal đang được đặt ở Left hoặc Right và Log Space đang hiện không có Terminal, nửa đó SHALL NOT được vẽ và phần còn lại SHALL chiếm hết Bottom View; khi quay lại một Log Space có Terminal, Terminal SHALL trở về chỗ đã đặt. Khi Terminal đang ở cửa sổ riêng và Log Space đang hiện không có Terminal, cửa sổ đó SHALL ghi "This Log Space has no Device to run commands on".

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
