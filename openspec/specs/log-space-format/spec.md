# log-space-format Specification

## Purpose
TBD - created by archiving change columns-follow-log-format. Update Purpose after archive.
## Requirements
### Requirement: Log Format đang áp của một Log Space
Một Log Space có đúng một file SHALL được đọc bằng Log Format của file đó. Một Log Space có từ hai file SHALL được đọc bằng Log Format của Log Space: mọi dòng của mọi file trong nó SHALL được tách bằng format đó, và Log Format riêng của từng file SHALL NOT được dùng. Quy tắc này SHALL áp dụng cho cả Static Log Space và Live Log Space.

#### Scenario: Log Space nhiều file
- **WHEN** Log Space "Checkout" có `api.log` (format riêng "api") và `worker.log` (format riêng "worker"), và Log Format của "Checkout" là "api"
- **THEN** các dòng của cả hai file được tách bằng "api"

#### Scenario: File mở riêng
- **WHEN** người dùng chọn "Open in new Log Space" trên `worker.log`
- **THEN** Log Space mới đọc `worker.log` bằng format "worker"

### Requirement: Giá trị ban đầu của Log Format của Log Space
Khi một Log Space được tạo từ nhiều file, Log Format của nó SHALL là Log Format đang áp của file đầu tiên. Khi file được thêm vào một Log Space đang có một file, Log Format của Log Space SHALL là Log Format của file đang có, để các cột đang hiện không đổi. Thêm file vào Log Space đã có từ hai file SHALL NOT đổi Log Format của Log Space. Khi Log Space chỉ còn một file, nó SHALL được đọc bằng Log Format riêng của file đó.

#### Scenario: Tạo từ hai file
- **WHEN** người dùng mở `api.log` và `worker.log` thành một Log Space, và `api.log` là file đầu tiên
- **THEN** Log Format của Log Space là format của `api.log`

#### Scenario: Add files
- **WHEN** Log Space một file `api.log` đang hiện các cột của format "api" và người dùng thêm `worker.log`
- **THEN** các cột đang hiện không đổi, thêm cột SOURCE

#### Scenario: Còn một file
- **WHEN** người dùng bỏ `api.log` khỏi Log Space, chỉ còn `worker.log`
- **THEN** Log Space được đọc bằng format "worker"

### Requirement: Nơi đặt Log Format
Menu chuột phải của một Log Space, có một hay nhiều file, SHALL có submenu "Log Format" liệt kê Auto-detect rồi mọi Log Format, mục đang dùng có dấu tick; chọn một mục SHALL áp nó ngay, SHALL NOT mở trình soạn hay Settings. Với Log Space một file, mục chọn là Log Format riêng của file đó; với Log Space nhiều file, là Log Format của Log Space. Menu của một dòng file trong Log Space nhiều file SHALL có submenu "Log Format" để chọn Log Format riêng của file đó. Format chọn cho một file SHALL được giữ theo đường dẫn của file và thắng glob; nếu format đó không còn, glob quyết định lại. Đổi Log Format riêng của một file SHALL NOT đổi cách file đó hiện trong Log Space nhiều file.

#### Scenario: Log Space nhiều file
- **WHEN** người dùng chuột phải Log Space "Checkout" có hai file
- **THEN** menu có submenu "Log Format" với "api" được tick, và chọn "worker" trong đó tách lại mọi dòng của "Checkout" bằng "worker"

#### Scenario: Dòng file
- **WHEN** người dùng chuột phải `worker.log` trong "Checkout" và chọn "Log Format › syslog"
- **THEN** các dòng trong "Checkout" không đổi, và khi `worker.log` được mở một mình nó đọc bằng "syslog"

#### Scenario: Log Space một file
- **WHEN** người dùng chuột phải Log Space chỉ có `gateway.log` và chọn "Log Format › syslog"
- **THEN** `gateway.log` được đọc lại bằng "syslog", và lần sau mở `gateway.log` một mình nó vẫn đọc bằng "syslog"

#### Scenario: Đổi format của file
- **WHEN** người dùng đổi format riêng của `worker.log` trong lúc "Checkout" đang mở
- **THEN** các dòng của `worker.log` trong "Checkout" không đổi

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

