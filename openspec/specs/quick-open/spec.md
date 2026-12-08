# quick-open Specification

## Purpose
Mở nhanh log trỏ tới server hoặc file đã dùng bằng một click: Follow Device ở dock Devices, và Recent Opens trong file picker (⌘O). Đây là hai chỗ duy nhất bắt đầu đọc mà không qua bước chọn trong picker (luật L28).

## Requirements

### Requirement: Follow Device bằng một click
Mỗi dòng Device trong dock Devices SHALL có nút ▶ Follow, hiện khi rê chuột lên dòng và luôn hiện ở dòng đang chọn. Bấm ▶ SHALL tạo một Live Log Space mới đặt tên theo Device và SHALL mở nó ngay, không qua picker. Thứ được theo dõi SHALL tuỳ Connection Type của Device: SSH theo dõi các file và glob của Recent Open mới nhất trên Device đó (glob là Live Glob); ADB theo dõi Logcat với các buffer đã chọn trong tab Device; Serial theo dõi Serial Stream của cổng; Telnet đăng nhập rồi chạy Log Command. Nếu một Live Log Space đã đọc đúng thứ đó trên Device này, hệ thống SHALL mở Live Log Space đó và SHALL NOT tạo thêm. Device SSH chưa có Recent Open nào SHALL mở file picker ở `/var/log/` của Device đó; Device Telnet chưa có Log Command SHALL hỏi lệnh. Device cần câu hỏi đăng nhập (ví dụ mã một lần) SHALL hỏi trước khi theo dõi. Sau khi bấm, hệ thống SHALL báo đã làm gì: theo dõi gì trong Log Space nào, hoặc mở Log Space nào.

#### Scenario: SSH theo dõi lại thứ đã mở lần trước
- **WHEN** Recent Open mới nhất trên "prod-2" là `/var/log/api/app.log` và `/var/log/nginx/error.log`, chưa Live Log Space nào theo dõi chúng, và người dùng bấm ▶ ở "prod-2"
- **THEN** Live Log Space mới "prod-2" được tạo, theo dõi hai file đó và được mở

#### Scenario: Đã có Live Log Space
- **WHEN** "api-prod" đã theo dõi `/var/log/api/*.log` trên "prod-1", đó cũng là Recent Open mới nhất trên "prod-1", và người dùng bấm ▶ ở "prod-1"
- **THEN** "api-prod" được mở và không có Live Log Space mới

#### Scenario: SSH chưa mở gì
- **WHEN** chưa có Recent Open nào trên "pi-home" và người dùng bấm ▶ ở "pi-home"
- **THEN** file picker mở ở `pi-home:/var/log/` và chưa có gì được theo dõi

#### Scenario: ADB theo dõi Logcat
- **WHEN** "pixel-7" là Device ADB với buffer main, system, crash và người dùng bấm ▶
- **THEN** Live Log Space mới "pixel-7" theo dõi Logcat của ba buffer đó

#### Scenario: Serial theo dõi cổng
- **WHEN** "board-01" là Device Serial ở `/dev/tty.usbserial-1410`, 115200, và người dùng bấm ▶
- **THEN** Live Log Space mới "board-01" theo dõi Serial Stream của cổng đó

#### Scenario: Telnet chạy Log Command
- **WHEN** "router-old" là Device Telnet có Log Command `logread -f` và người dùng bấm ▶
- **THEN** hệ thống đăng nhập "router-old", chạy `logread -f` và đầu ra của nó vào Live Log Space mới "router-old"

#### Scenario: Trùng tên Log Space
- **WHEN** đã có Log Space tên "prod-2" theo dõi file khác, và người dùng bấm ▶ ở "prod-2"
- **THEN** Live Log Space mới được đặt tên "prod-2 (2)"

### Requirement: Menu ▾ cạnh Follow Device
Cạnh nút ▶ của mỗi dòng Device SHALL có nút ▾ mở menu. Mục đầu SHALL làm đúng việc của ▶ và ghi rõ nó đọc gì. Các mục còn lại SHALL tuỳ Connection Type:
- SSH: "Follow last opened", "Follow other files…" (file picker trên Device đó với ô đường dẫn trống, không mục nào được tick), "Add to a Log Space…".
- ADB: "Follow logcat", "Follow one app…" (chọn một package; chỉ dòng của app đó), "Follow files on the device…" (file picker ở `/sdcard/` của Device), "Add to a Log Space…".
- Serial: "Follow the port", "Add to a Log Space…".
- Telnet: "Follow the Log command", "Follow another command…" (gõ một lệnh; đầu ra là log), "Add to a Log Space…".
"Add to a Log Space…" SHALL cho chọn một Live Log Space đang có rồi thêm thứ đọc từ Device đó vào, thay vì tạo Live Log Space mới.

#### Scenario: Theo dõi file khác
- **WHEN** người dùng chọn ▾ › "Follow other files…" ở "prod-2"
- **THEN** picker mở trên "prod-2" với ô đường dẫn trống, không mục nào được tick, và người dùng gõ `/opt/app/debug.log` rồi Follow thì chỉ file đó được theo dõi

#### Scenario: File trên điện thoại
- **WHEN** người dùng chọn ▾ › "Follow files on the device…" ở "pixel-7"
- **THEN** picker mở ở `pixel-7:/sdcard/` và chưa có gì được theo dõi

#### Scenario: Thêm vào Log Space có sẵn
- **WHEN** người dùng chọn ▾ › "Add to a Log Space…" ở "prod-3" rồi chọn "api-prod" và `/var/log/api/*.log`
- **THEN** "api-prod" theo dõi thêm `/var/log/api/*.log` trên "prod-3" và không có Live Log Space mới

### Requirement: Recent Opens mở lại bằng một click
File picker SHALL liệt kê Recent Opens: những lần mở hoặc theo dõi gần đây qua picker, kể cả file trên máy và trên server, mỗi mục nhớ file, glob, Device và Log Space đã dùng. Click một mục SHALL làm lại đúng việc đó (Open cho file trên máy, Follow cho file trên server) rồi đóng picker; nhãn Follow hoặc Open kèm ⏎ SHALL hiện khi rê chuột hoặc khi mục đang được chọn. Mỗi mục SHALL có nút ⋯ để mở picker với lựa chọn đó điền sẵn, cho người dùng đổi trước khi mở. Nếu Log Space cũ không còn, hệ thống SHALL tạo Log Space mới như lần đầu. Nếu Log Space cũ đang mở và đã chứa đúng các file đó, hệ thống SHALL chỉ chuyển tới nó.

#### Scenario: Mở lại glob trên nhiều server
- **WHEN** Recent Opens có `*.log` trên `prod-*:/var/log/api` đã theo dõi trong "api-prod", và người dùng click mục đó
- **THEN** "api-prod" theo dõi lại `*.log` trên prod-1, prod-2, prod-3 và picker đóng

#### Scenario: Đổi trước khi mở
- **WHEN** người dùng bấm ⋯ ở mục `app.log · prod-2:/var/log/api`
- **THEN** picker hiện thư mục `prod-2:/var/log/api/` với `app.log` đã tick và chưa có gì được theo dõi

#### Scenario: Log Space cũ đã bị xoá
- **WHEN** mục `logs.zip` từng mở vào "payments" nhưng "payments" đã bị xoá, và người dùng click mục đó
- **THEN** một Static Log Space mới được tạo cho `logs.zip`
