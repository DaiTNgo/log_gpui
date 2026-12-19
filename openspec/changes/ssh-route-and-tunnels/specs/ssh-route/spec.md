## ADDED Requirements

### Requirement: Route là một lựa chọn của SSH Device
Form của SSH Device SHALL có section Route với đúng một trong bốn lựa chọn: "Direct", "Jump Server", "Proxy", "Proxy command". Mặc định SHALL là "Direct". Chọn một cách SHALL xoá phần nháp của cách khác khỏi lần Save đó (chỉ cách đang chọn được lưu). Device đã có Jump Server từ trước SHALL được mở với Route "Jump Server" và Jump Server đó. Route của một Jump Server SHALL áp dụng khi kết nối tới chính nó, kể cả khi nó là một tầng trong chuỗi của Device khác.

#### Scenario: Device cũ có Jump Server
- **WHEN** Device "db" được lưu trước change này với Jump Server "bastion"
- **THEN** form của "db" hiện Route "Jump Server" với "bastion" được chọn

#### Scenario: Chuỗi qua Jump Server có proxy
- **WHEN** "db" có Route Jump Server "bastion", và "bastion" có Route Proxy SOCKS5 `corp-proxy:1080`
- **THEN** kết nối tới "db" đi qua `corp-proxy:1080` tới "bastion" rồi từ "bastion" tới "db"

### Requirement: Proxy SOCKS và HTTP
Với Route "Proxy", form SHALL cho chọn loại SOCKS5, SOCKS4 hoặc HTTP, và nhập host, port (mặc định 1080 cho SOCKS, 8080 cho HTTP), user và password tuỳ chọn. Hệ thống SHALL mở kết nối TCP tới proxy, yêu cầu proxy nối tới host và port của Device (SOCKS5 CONNECT với hoặc không có user/password, SOCKS4/4a CONNECT, HTTP `CONNECT host:port` với Basic auth nếu có user), rồi SHALL chạy SSH trên kết nối đó. Password của proxy SHALL được hỏi khi kết nối và chỉ được giữ trong Keychain khi người dùng chọn nhớ, như password của Device. Proxy từ chối SHALL hiện lý do của proxy trong kết quả Test và lỗi kết nối.

#### Scenario: Qua SOCKS5
- **WHEN** Device "web1" có Route Proxy SOCKS5 `127.0.0.1:1080` và người dùng bấm Test
- **THEN** kết nối SSH tới "web1" đi qua proxy đó và Test báo thành công

#### Scenario: HTTP proxy từ chối
- **WHEN** Route là Proxy HTTP `proxy.corp:8080` và proxy trả `407 Proxy Authentication Required`
- **THEN** Test thất bại với "Proxy proxy.corp:8080 refused: 407 Proxy Authentication Required"

### Requirement: Proxy command
Với Route "Proxy command", form SHALL có một ô lệnh. Hệ thống SHALL thay `%h` bằng host, `%p` bằng port, `%r` bằng user, `%n` bằng host như đã gõ, `%%` bằng `%`; token khác SHALL làm Save bị từ chối với "Unknown token %x". Mỗi lần Device kết nối (người dùng kết nối, một Log Space đọc nó, một Port Forward được bật, hoặc kết nối lại sau khi mất), hệ thống SHALL chạy lệnh trên máy này, trên macOS và Linux qua `/bin/sh -c "exec <lệnh>"`, trên Windows theo cách của Win32-OpenSSH, ở thư mục home, và SHALL dùng stdin/stdout của nó làm đường SSH. Stderr của lệnh SHALL được giữ (4 KB cuối) và hiện trong kết quả Test và lỗi kết nối, kèm mã thoát. Lệnh SHALL bị dừng (cả nhóm tiến trình của nó) khi kết nối đóng hoặc app thoát. Dòng Device và tab của Device SHALL ghi "via command" cạnh route.

#### Scenario: ssh -W qua gateway
- **WHEN** Device "db" (host `10.0.1.9`, port 22) có Proxy command `ssh -W %h:%p gw.corp` và người dùng kết nối
- **THEN** app chạy `ssh -W 10.0.1.9:22 gw.corp` trên máy này và SSH tới "db" đi qua stdin/stdout của nó

#### Scenario: Lệnh thất bại
- **WHEN** Proxy command thoát với mã 255 và stderr "ssh: connect to host gw.corp port 22: Connection refused"
- **THEN** Test thất bại với "Proxy command exited 255: ssh: connect to host gw.corp port 22: Connection refused"

#### Scenario: Token lạ
- **WHEN** người dùng nhập Proxy command `nc %h %x` và bấm Save
- **THEN** Save bị từ chối với "Unknown token %x" và Device không đổi

#### Scenario: Ngắt kết nối dừng lệnh
- **WHEN** "db" đang kết nối qua Proxy command và người dùng bấm Disconnect
- **THEN** tiến trình của Proxy command và các tiến trình con của nó đã dừng

### Requirement: Proxy command không do agent hay app tự khởi động
Proxy command SHALL chỉ được đặt bởi người dùng: gõ trong form, hoặc tích dòng có nó trong dialog Import. Agent qua MCP Server SHALL NOT đặt hay đổi Route, và SHALL NOT kết nối, kết nối lại hay Test một Device mà chuỗi route (của nó hoặc của bất kỳ Jump Server nào trong chuỗi) có Proxy command, kể cả khi "Allow devices" bật và Device được tích "Agents may use this Device"; lời gọi đó SHALL trả lỗi nói Device chạy lệnh trên máy này. Agent SHALL vẫn đọc được dòng log của một Log Space mà người dùng đã kết nối. Mở app hay mở lại một Project SHALL NOT tự kết nối Device nào, nên SHALL NOT tự chạy Proxy command.

#### Scenario: Agent bị từ chối
- **WHEN** "Allow devices" bật, "db" được tích "Agents may use this Device" và có Proxy command, và agent yêu cầu kết nối "db"
- **THEN** yêu cầu bị từ chối với lỗi nói "db" chạy một lệnh trên máy này, và không tiến trình nào được chạy

#### Scenario: Qua Jump Server có Proxy command
- **WHEN** "db" có Route Jump Server "bastion", "bastion" có Proxy command, và agent yêu cầu kết nối "db"
- **THEN** yêu cầu bị từ chối và không tiến trình nào được chạy

#### Scenario: Mở app
- **WHEN** người dùng mở app với một Project có Log Space đọc từ "db" (có Proxy command)
- **THEN** Proxy command không chạy cho tới khi người dùng mở tab đó hoặc kết nối "db"
