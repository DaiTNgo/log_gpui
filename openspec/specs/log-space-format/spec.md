# log-space-format Specification

## Purpose
TBD - created by archiving change columns-follow-log-format. Update Purpose after archive.
## Requirements
### Requirement: Log Format đang áp của một Log Space
Một Log Space có đúng một file SHALL được đọc bằng Source File's Log Format của file đó; khi không có, bằng File's Own Log Format của nó. Một Log Space có từ hai file SHALL được đọc bằng Log Format của Log Space: khi xem cả Log Space, mọi dòng của mọi file trong nó SHALL được tách bằng format đó, và Source File's Log Format cũng như File's Own Log Format của từng file SHALL NOT được dùng. Một Source File Shown Alone SHALL được đọc theo requirement "Source File Shown Alone". Quy tắc này SHALL áp dụng cho cả Static Log Space và Live Log Space.

#### Scenario: Log Space nhiều file
- **WHEN** Log Space "Checkout" có `api.log` (format riêng "api") và `worker.log` (format riêng "worker"), và Log Format của "Checkout" là "api"
- **THEN** khi xem cả "Checkout", các dòng của cả hai file được tách bằng "api"

#### Scenario: File mở riêng
- **WHEN** `worker.log` trong "Checkout" chưa có Source File's Log Format và người dùng chọn "Open in new Log Space" trên nó
- **THEN** Log Space mới đọc `worker.log` bằng format "worker"

#### Scenario: Open in new Log Space mang Source File's Log Format sang
- **WHEN** Source File's Log Format của `worker.log` trong "Checkout" là "syslog" và người dùng chọn "Open in new Log Space" trên nó
- **THEN** Log Space mới đọc `worker.log` bằng "syslog"

### Requirement: Giá trị ban đầu của Log Format của Log Space
Khi một Log Space được tạo từ nhiều file, Log Format của nó SHALL là Log Format đang áp của file đầu tiên, và các Source File SHALL chưa có Source File's Log Format. Khi file được thêm vào một Log Space đang có một file, Log Format của Log Space SHALL là Log Format đang áp của file đang có, để các cột đang hiện không đổi. Thêm file vào Log Space đã có từ hai file SHALL NOT đổi Log Format của Log Space, và file mới SHALL chưa có Source File's Log Format. Khi Log Space chỉ còn một file, nó SHALL được đọc bằng Source File's Log Format của file đó, không có thì bằng File's Own Log Format; Log Format của Log Space SHALL được giữ cho khi Log Space lại có từ hai file.

#### Scenario: Tạo từ hai file
- **WHEN** người dùng mở `api.log` và `worker.log` thành một Log Space, và `api.log` là file đầu tiên
- **THEN** Log Format của Log Space là format của `api.log`

#### Scenario: Add files
- **WHEN** Log Space một file `api.log` đang hiện các cột của format "api" và người dùng thêm `worker.log`
- **THEN** các cột đang hiện không đổi, thêm cột SOURCE

#### Scenario: Còn một file
- **WHEN** `worker.log` chưa có Source File's Log Format và người dùng bỏ `api.log` khỏi Log Space, chỉ còn `worker.log`
- **THEN** Log Space được đọc bằng format "worker"

#### Scenario: Còn một file có Source File's Log Format
- **WHEN** Source File's Log Format của `worker.log` là "syslog" và người dùng bỏ `api.log` khỏi Log Space
- **THEN** Log Space được đọc bằng "syslog"

### Requirement: Nơi đặt Log Format
Menu chuột phải của một Log Space, có một hay nhiều file, SHALL có submenu "Log Format" liệt kê Auto-detect rồi mọi Log Format, mục đang dùng có dấu tick; chọn một mục SHALL áp nó ngay, SHALL NOT mở trình soạn hay Settings. Với Log Space một file, mục chọn là File's Own Log Format của file đó, giữ theo đường dẫn của file và thắng glob; nếu format đó không còn, glob quyết định lại. Với Log Space nhiều file, mục chọn là Log Format của Log Space (xem requirement "Hỏi dùng cho mọi file"). Menu của một dòng file trong Log Space nhiều file SHALL có submenu "Log Format" đặt Source File's Log Format của file đó, chỉ trong Log Space đó; mục được tick là format file đó đọc khi Shown Alone. Đổi Source File's Log Format SHALL NOT đổi cách các dòng hiện khi xem cả Log Space, và SHALL NOT đổi File's Own Log Format.

#### Scenario: Log Space nhiều file
- **WHEN** người dùng chuột phải Log Space "Checkout" có hai file
- **THEN** menu có submenu "Log Format" với "api" được tick, và chọn "worker" trong đó tách lại mọi dòng của "Checkout" bằng "worker"

#### Scenario: Dòng file
- **WHEN** người dùng chuột phải `worker.log` trong "Checkout" và chọn "Log Format › syslog"
- **THEN** các dòng khi xem cả "Checkout" không đổi, `worker.log` Shown Alone trong "Checkout" đọc bằng "syslog", và `worker.log` mở một mình ở nơi khác vẫn đọc bằng File's Own Log Format của nó

#### Scenario: Log Space một file
- **WHEN** người dùng chuột phải Log Space chỉ có `gateway.log` và chọn "Log Format › syslog"
- **THEN** `gateway.log` được đọc lại bằng "syslog", và lần sau mở `gateway.log` một mình nó vẫn đọc bằng "syslog"

#### Scenario: Đổi format của file
- **WHEN** người dùng đổi Source File's Log Format của `worker.log` trong lúc xem cả "Checkout"
- **THEN** các dòng của `worker.log` khi xem cả "Checkout" không đổi

#### Scenario: Đổi format của Log Space
- **WHEN** người dùng đổi Log Format của "Checkout" từ "api" sang "worker"
- **THEN** mọi dòng của cả hai file được tách lại bằng "worker", và các cột của hai view là các cột của "worker"

### Requirement: File có format khác trong Log Space
Dòng không khớp Log Format của Log Space SHALL vẫn là một hàng, giữ nguyên text trong MESSAGE, với các ô không đọc được để trống. File mà không dòng nào đọc được timestamp SHALL được xếp sau mọi dòng khác của Log Space. Dòng file trong sidebar SHALL có dấu cảnh báo khi phần lớn dòng của file không khớp Log Format của Log Space.

#### Scenario: Dòng không khớp
- **WHEN** một dòng của `worker.log` không khớp format "api" của Log Space
- **THEN** dòng đó là một hàng có đủ text trong MESSAGE, và các ô LEVEL, MODULE của nó trống

#### Scenario: File không đọc được timestamp
- **WHEN** không dòng nào của `worker.log` đọc được timestamp bằng format "api"
- **THEN** các dòng của `worker.log` nằm sau mọi dòng của `api.log`, và dòng `worker.log` trong sidebar có dấu cảnh báo

### Requirement: Source File Shown Alone
Một Source File Shown Alone trong Log Space nhiều file SHALL được đọc bằng Source File's Log Format của nó; khi không có, bằng File's Own Log Format, rồi glob, rồi Auto-detect. Khi format đó là Log Format của Log Space, các dòng SHALL hiện ngay từ cách Log Space đã đọc. Khi khác, file SHALL được đọc lại ở nền, có progress, các dòng hiện dần khi đọc được, và view SHALL luôn đọc và cuộn được; kết quả SHALL được giữ đến khi Log Space đóng, nên quay lại file đó SHALL NOT đọc lại. Các cột khi Shown Alone SHALL là các cột của format file đó đọc bằng. Đổi Source File's Log Format SHALL đọc lại file đó khi nó Shown Alone.

#### Scenario: Chưa có Source File's Log Format
- **WHEN** "Checkout" đọc bằng "api", `worker.log` chưa có Source File's Log Format và File's Own Log Format của nó là "worker", và người dùng mở `worker.log` từ dòng của nó trong sidebar
- **THEN** `worker.log` được đọc lại bằng "worker" với progress, và các cột là các cột của "worker"

#### Scenario: Cùng format với Log Space
- **WHEN** Source File's Log Format của `worker.log` là "api", bằng Log Format của "Checkout", và người dùng mở `worker.log` từ sidebar
- **THEN** các dòng hiện ngay, không đọc lại

#### Scenario: Quay lại
- **WHEN** người dùng đã xem `worker.log` Shown Alone bằng "worker", chuyển sang xem cả "Checkout", rồi mở lại `worker.log`
- **THEN** `worker.log` hiện ngay, không đọc lại

### Requirement: Hỏi dùng cho mọi file
Chọn Log Format của một Log Space nhiều file SHALL áp nó ngay cho Log Space. Khi có ít nhất một Source File mà format nó đọc khi Shown Alone khác format vừa chọn, một card nhỏ trên cửa sổ SHALL hỏi, liệt kê tối đa ba file đó cùng format của từng file, rồi "and N more" khi còn nữa, với hai nút "Keep their formats" và "Use ‹format› for every file". Khi mọi Source File đã đọc riêng bằng format đó, SHALL NOT hỏi. "Use ‹format› for every file" SHALL ghi format đó, kể cả Auto-detect, thành Source File's Log Format của từng file trong Log Space; File's Own Log Format SHALL NOT đổi. "Keep their formats", Esc hay bấm ra ngoài SHALL giữ Source File's Log Format của các file như cũ. Lựa chọn này SHALL chỉ áp một lần: file thêm sau SHALL NOT nhận nó. Một ⌘Z SHALL trả lại cả Log Format của Log Space và Source File's Log Format của mọi file mà lựa chọn đã ghi.

#### Scenario: Dùng cho mọi file
- **WHEN** "Checkout" có `api.log` (đọc riêng bằng "api") và `worker.log` (đọc riêng bằng "worker"), người dùng chọn "Log Format › nginx" trên "Checkout" rồi bấm "Use nginx for every file"
- **THEN** cả "Checkout" đọc bằng "nginx", `api.log` và `worker.log` Shown Alone cũng đọc bằng "nginx", và `worker.log` mở một mình ở nơi khác vẫn đọc bằng "worker"

#### Scenario: Giữ format của các file
- **WHEN** người dùng chọn "Log Format › nginx" trên "Checkout" rồi bấm Esc trên card
- **THEN** cả "Checkout" đọc bằng "nginx", và `worker.log` Shown Alone vẫn đọc bằng "worker"

#### Scenario: Không cần hỏi
- **WHEN** mọi file của "Checkout" đọc riêng bằng "nginx" và người dùng chọn "Log Format › nginx" trên "Checkout"
- **THEN** không có card nào hiện

#### Scenario: Auto-detect cho mọi file
- **WHEN** File's Own Log Format của `worker.log` là "worker", người dùng chọn "Log Format › Auto-detect" trên "Checkout" rồi bấm "Use Auto-detect for every file"
- **THEN** `worker.log` Shown Alone đọc bằng Auto-detect, không phải "worker"

#### Scenario: Undo
- **WHEN** người dùng vừa chọn "nginx" cho "Checkout" với "Use nginx for every file" rồi bấm ⌘Z
- **THEN** "Checkout" đọc lại bằng format cũ, và mỗi file đọc riêng lại bằng format cũ của nó

#### Scenario: File thêm sau
- **WHEN** người dùng đã chọn "Use nginx for every file" cho "Checkout" rồi thêm `cron.log` có File's Own Log Format "syslog"
- **THEN** `cron.log` Shown Alone đọc bằng "syslog"

### Requirement: Chip Log Format khi Shown Alone
Khi một Source File Shown Alone, chip Log Format trên status bar SHALL hiện format file đó đang đọc bằng. Trình soạn mở từ chip đó SHALL ghi ở đầu rằng file này đọc riêng bằng format đó trong Log Space này, và "Use another…" của nó SHALL đặt Source File's Log Format của file, không phải Log Format của Log Space.

#### Scenario: Chip
- **WHEN** `worker.log` Shown Alone trong "Checkout" đọc bằng "worker"
- **THEN** chip Log Format hiện "worker"

#### Scenario: Use another
- **WHEN** người dùng mở trình soạn từ chip đó, chọn "Use another…" rồi "syslog"
- **THEN** `worker.log` Shown Alone đọc lại bằng "syslog", và Log Format của "Checkout" không đổi

### Requirement: Live Log Space giữ format theo tên file
Trong Live Log Space, Source File's Log Format SHALL được giữ theo tên file trong Log Space đó, và các requirement trên SHALL áp như với Static Log Space.

#### Scenario: Live
- **WHEN** Live Log Space "Devices" có hai file và người dùng chọn "Log Format › syslog" trên dòng `kernel.log`
- **THEN** `kernel.log` Shown Alone trong "Devices" đọc bằng "syslog", kể cả sau khi Live Log Space kết nối lại

### Requirement: MCP đặt Log Format
Lệnh `log_space.set_format` SHALL nhận `every` (mặc định false) và SHALL NOT hiện card. Không có `file`, lệnh SHALL đặt Log Format của Log Space; với `every` true, nó SHALL cũng ghi format đó thành Source File's Log Format của mọi file như "Use ‹format› for every file"; với `every` false, như "Keep their formats". Với `file` trong Log Space nhiều file, lệnh SHALL đặt Source File's Log Format của file đó.

#### Scenario: Agent dùng every
- **WHEN** agent gọi `log_space.set_format` cho "Checkout" với format "nginx" và `every` true
- **THEN** "Checkout" và mọi file của nó Shown Alone đọc bằng "nginx", và không có card nào hiện

### Requirement: Log Space nhiều file từ bản cũ
Một Log Space nhiều file được lưu từ bản trước khi có Source File's Log Format SHALL, khi nạp, cho mỗi Source File Source File's Log Format bằng Log Format của Log Space, để Source File Shown Alone hiện như trước.

#### Scenario: Nâng cấp
- **WHEN** "Checkout" được lưu từ bản cũ, đọc bằng "api", và người dùng mở `worker.log` Shown Alone sau khi nâng cấp
- **THEN** `worker.log` đọc bằng "api", như trước khi nâng cấp
