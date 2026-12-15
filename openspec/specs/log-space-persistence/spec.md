# log-space-persistence Specification

## Purpose
Log Space sống tách khỏi tab và qua lần khởi động: khôi phục tab, xử lý file không còn, và dọn dữ liệu app tự làm ra khi Remove.
## Requirements
### Requirement: Log Space sống tách khỏi tab
Hệ thống SHALL giữ một Log Space cho tới khi người dùng Remove nó. Đóng tab của Log Space hoặc File View của nó SHALL NOT bỏ Log Space khỏi sidebar.

#### Scenario: Đóng tab
- **WHEN** Log Space "Payment" đang mở trong một tab và người dùng bấm ✕ trên tab đó
- **THEN** tab đóng, "Payment" vẫn nằm trong sidebar với tên mờ, và bấm "Payment" mở lại tab với đúng các file đó

#### Scenario: Close All
- **WHEN** ba Log Space đang mở và người dùng chọn Close All
- **THEN** không còn tab nào và sidebar vẫn có đủ ba Log Space

### Requirement: Log Space được lưu qua lần khởi động
Hệ thống SHALL lưu mọi Log Space và khôi phục chúng khi khởi động. Mỗi Log Space SHALL giữ: tên, loại (Static hay Live), danh sách file (file local, kể cả Unpacked File, Remote Copy, Remote File và Live Glob kèm Device và Starting Time; Log Space mới SHALL NOT lưu Archive Entry), thứ tự file, công tắc Log Name Column, Filter, Highlights, chế độ xem và Bookmark của Static Log Space. Search Expression, các Focus Tab, Focus Find và Find Filter SHALL NOT được giữ, theo spec `focus-group`. Vị trí cuộn và dòng đang chọn SHALL NOT được giữ. Một thay đổi SHALL được ghi mà không cần người dùng lưu.

#### Scenario: Thoát rồi mở lại
- **WHEN** Static Log Space "Payment" có Filter `level = ERROR`, Search `timeout` và hai Focus Tab, người dùng thoát rồi mở lại app và mở "Payment"
- **THEN** "Payment" có đúng các file đó và Filter `level = ERROR`, ô Search rỗng, và chỉ có một Focus Tab

#### Scenario: Filter theo từng Log Space
- **WHEN** "Payment" có Filter `level = ERROR`, "Auth" không có Filter, và người dùng chuyển từ tab "Payment" sang tab "Auth"
- **THEN** "Auth" hiện mọi dòng, và chuyển lại "Payment" vẫn có Filter `level = ERROR`

### Requirement: Khôi phục tab khi khởi động
Khi khởi động, hệ thống SHALL mở lại các tab Log Space và File View đang mở lúc thoát, đúng thứ tự, ở dạng Dormant. Tab đang xem lúc thoát SHALL được kích hoạt và đọc ngay. Nếu đó là Live Log Space, hệ thống SHALL kết nối Device ngay; kết nối lỗi SHALL hiện như mọi lỗi kết nối, kèm Retry.

#### Scenario: Ba tab
- **WHEN** lúc thoát có tab "Payment", File View `api.log` và "Auth" (đang xem), rồi người dùng mở lại app
- **THEN** ba tab có lại theo thứ tự đó, "Auth" đang xem và đã đọc, hai tab kia chưa đọc file cho tới khi được mở

#### Scenario: Device không tới được
- **WHEN** tab đang xem lúc thoát là Live Log Space trên `prod-2`, và lúc mở lại app `prod-2` không tới được
- **THEN** tab hiện lỗi kết nối với Retry, và các tab khác không bị ảnh hưởng

### Requirement: File không còn khi mở lại
Khi mở một Log Space đã lưu mà một file của nó không còn, hệ thống SHALL vẫn mở Log Space với các file còn lại. File thiếu SHALL được đánh dấu "Missing" trên sidebar, với "Locate…" để chọn lại đường dẫn và "Remove from Log Space". Unpacked File không còn trên đĩa SHALL là "Missing" như mọi file local; hệ thống SHALL NOT tự giải nén lại nó. Archive Entry của một Log Space lưu từ bản trước SHALL được chuyển khi Log Space đó được mở, theo spec `archive-unpack`: Archive còn thì entry thành Unpacked File; Archive mất thì entry là "Missing".

#### Scenario: File local bị xoá
- **WHEN** Log Space "Payment" có `api.log` và `worker.log`, `worker.log` đã bị xoá, và người dùng mở "Payment"
- **THEN** view hiện các dòng của `api.log`, và `worker.log` trên sidebar có nhãn "Missing"

#### Scenario: Locate
- **WHEN** người dùng chọn "Locate…" trên `worker.log` bị Missing và chọn `/tmp/worker.log`
- **THEN** `worker.log` được đọc từ `/tmp/worker.log`, giữ chỗ của nó trong Log Space, và nhãn "Missing" biến mất

#### Scenario: Unpacked File bị người dùng xoá
- **WHEN** Log Space "logs" có Unpacked File `~/Downloads/logs/a.log`, người dùng đã xoá folder `~/Downloads/logs/`, và mở "logs"
- **THEN** `a.log` trên sidebar có nhãn "Missing" kèm "Locate…", và không có gì được giải nén lại

#### Scenario: Archive Entry cũ, Archive còn
- **WHEN** Log Space "old" lưu từ bản trước có Archive Entry `~/Downloads/logs.tar.gz › a.log`, `logs.tar.gz` vẫn còn, và người dùng mở "old"
- **THEN** `~/Downloads/logs/a.log` được tạo và đọc, không có nhãn "Missing", và "old" được lưu lại với Unpacked File đó

#### Scenario: Archive Entry cũ, Archive mất
- **WHEN** Log Space "old" có Archive Entry `~/Downloads/logs.tar.gz › a.log` và `logs.tar.gz` không còn
- **THEN** `a.log` có nhãn "Missing" kèm "Locate…"

### Requirement: Dọn dữ liệu app tự làm ra
Khi Remove Log Space, Remote Copy mà không còn Log Space nào dùng SHALL được xoá, nhưng chỉ khi không còn Undo được nữa (thông báo Undo đóng, hoặc app thoát). Hệ thống SHALL NOT xoá file nào ngoài thư mục dữ liệu của app. Unpacked File, kể cả những file nằm trong folder `Extracted/` của app, SHALL NOT bao giờ bị xoá. Folder `archive-cache/` của bản trước SHALL bị xoá khi không còn Log Space đã lưu nào chứa Archive Entry.

#### Scenario: Remote Copy không ai dùng
- **WHEN** Remote Copy `web1:/app/app.log` chỉ thuộc Log Space "Checkout", người dùng Remove "Checkout" và thông báo Undo đóng
- **THEN** bản sao của `web1:/app/app.log` trong thư mục dữ liệu của app bị xoá

#### Scenario: Undo trước khi dọn
- **WHEN** người dùng Remove "Checkout" rồi nhấn ⌘Z khi thông báo còn hiện
- **THEN** "Checkout" quay lại và Remote Copy của nó vẫn đọc được

#### Scenario: Unpacked File không bị dọn
- **WHEN** Unpacked File `~/Downloads/logs/a.log` chỉ thuộc Log Space "A", người dùng Remove "A" và thông báo Undo đóng
- **THEN** `~/Downloads/logs/a.log` vẫn còn

#### Scenario: Archive cache cũ hết người dùng
- **WHEN** Log Space cuối cùng còn Archive Entry đã được chuyển sang Unpacked File, và app khởi động lại
- **THEN** folder `archive-cache/` của bản trước không còn, và không file nào ngoài folder đó bị xoá
