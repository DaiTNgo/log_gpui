## ADDED Requirements

### Requirement: Lệnh shell nhớ thư mục giữa các lệnh
Terminal SHALL giữ một thư mục hiện tại cho mỗi Device của nó. Mỗi dòng `!` SHALL chạy trong thư mục hiện tại của Device mà nó chạy trên đó. Khi lệnh kết thúc, thư mục hiện tại SHALL được đặt thành thư mục mà lệnh kết thúc ở đó. Trước lệnh `!` đầu tiên trên một Device, lệnh SHALL chạy ở thư mục đăng nhập.

Thư mục hiện tại SHALL chỉ được giữ trong bộ nhớ, trong lần chạy app này, cho Terminal của Live Log Space đó. Hệ thống SHALL NOT ghi nó ra file. Nó SHALL mất khi Log Space bị đóng hoặc app thoát, và SHALL còn nguyên khi kết nối tới Device bị mất rồi có lại.

Chỉ thư mục được giữ: biến môi trường, `export`, `source`, alias và function SHALL NOT được giữ sang lệnh sau. Terminal Command (kể cả các bước shell trong script của nó) SHALL NOT dùng và SHALL NOT đổi thư mục hiện tại.

Lệnh bị Stop, hoặc kết thúc mà không báo được thư mục (mất kết nối, lệnh tự `exit`), SHALL để thư mục hiện tại như cũ. Khi thư mục hiện tại không còn trên Device, lệnh SHALL chạy ở thư mục đăng nhập, console SHALL ghi "`<thư mục>` no longer exists; ran in the login folder", và thư mục hiện tại SHALL được đặt theo thư mục lệnh kết thúc. Exit status, output và số dòng lệnh gây ra SHALL như khi không có thư mục hiện tại.

#### Scenario: cd rồi lệnh sau
- **WHEN** trong Terminal của "api-prod" (Device "prod-2") người dùng chạy `!cd /var/log` rồi `!ls`
- **THEN** `!ls` liệt kê nội dung `/var/log` trên "prod-2"

#### Scenario: Kết nối lại
- **WHEN** thư mục hiện tại của "prod-2" là `/var/log`, kết nối bị mất rồi có lại, và người dùng chạy `!pwd`
- **THEN** console ghi `/var/log`

#### Scenario: Mở lại app
- **WHEN** người dùng thoát app, mở lại "api-prod" và chạy `!pwd`
- **THEN** console ghi thư mục đăng nhập trên "prod-2"

#### Scenario: Hai Device trong một Log Space
- **WHEN** Log Space theo dõi "prod-1" và "prod-2", người dùng chạy `!cd /srv` trên "prod-1", rồi chọn một dòng của "prod-2" và chạy `!pwd`
- **THEN** console ghi thư mục đăng nhập trên "prod-2", và thư mục hiện tại của "prod-1" vẫn là `/srv`

#### Scenario: Biến môi trường không được giữ
- **WHEN** người dùng chạy `!export FOO=1` rồi `!echo $FOO`
- **THEN** console ghi một dòng rỗng

#### Scenario: Terminal Command không theo thư mục
- **WHEN** thư mục hiện tại là `/var/log` và người dùng chạy Terminal Command `/where` có script `pwd`
- **THEN** console ghi thư mục đăng nhập, và thư mục hiện tại vẫn là `/var/log`

#### Scenario: Stop
- **WHEN** thư mục hiện tại là `/var/log`, người dùng chạy `!cd /tmp && sleep 100` rồi nhấn Stop
- **THEN** thư mục hiện tại vẫn là `/var/log`

#### Scenario: Thư mục đã bị xoá
- **WHEN** thư mục hiện tại là `/tmp/x`, `/tmp/x` bị xoá trên Device, và người dùng chạy `!pwd`
- **THEN** console ghi "/tmp/x no longer exists; ran in the login folder" rồi ghi thư mục đăng nhập, và exit status là 0

#### Scenario: Exit status giữ nguyên
- **WHEN** người dùng chạy `!cd /var/log && false`
- **THEN** dòng kết quả báo lệnh thất bại, và thư mục hiện tại là `/var/log`

### Requirement: Tab hoàn thành dòng shell
Khi dòng trong prompt bắt đầu bằng `!`, Tab SHALL hoàn thành từ cuối của dòng bằng cách hỏi Device mà dòng sẽ chạy trên đó, trong thư mục hiện tại của Device đó. Từ ở vị trí lệnh (từ đầu tiên, và từ đầu tiên sau `|`, `;`, `&&`, `||` hoặc `sudo`) mà không chứa `/` SHALL được hoàn thành thành tên lệnh; các từ khác SHALL được hoàn thành thành đường dẫn (tương đối theo thư mục hiện tại, tuyệt đối, hoặc bắt đầu bằng `~/`). File ẩn SHALL chỉ được gợi ý khi từ bắt đầu bằng `.`.

Một kết quả: hệ thống SHALL thay từ cuối bằng kết quả, kèm `/` nếu là thư mục hoặc một dấu cách nếu không phải. Nhiều kết quả: hệ thống SHALL điền phần chung dài nhất của chúng và SHALL mở danh sách gợi ý; trong danh sách, ↑↓ SHALL chọn, Tab và Enter SHALL nhận gợi ý đang chọn (Enter SHALL NOT chạy dòng), Esc SHALL đóng danh sách, và gõ tiếp SHALL lọc danh sách. Không có kết quả, Device offline, hoặc Device không trả lời trong 2 giây: hệ thống SHALL NOT đổi dòng. Kết quả về sau khi người dùng đã sửa dòng SHALL bị bỏ. Tên có dấu cách hoặc ký tự đặc biệt của shell SHALL được escape khi điền. Tab SHALL NOT đưa focus ra khỏi ô nhập.

#### Scenario: Một thư mục khớp
- **WHEN** thư mục hiện tại là thư mục nhà, người dùng gõ `!tail -f /var/lo` rồi nhấn Tab, và trên Device chỉ `/var/log` khớp
- **THEN** prompt ghi `!tail -f /var/log/`

#### Scenario: Đường dẫn tương đối theo thư mục hiện tại
- **WHEN** thư mục hiện tại là `/var/log`, người dùng gõ `!less sys` rồi nhấn Tab, và chỉ có file `syslog` khớp
- **THEN** prompt ghi `!less syslog ` (có dấu cách cuối)

#### Scenario: Nhiều kết quả
- **WHEN** thư mục hiện tại là `/var/log`, có `nginx-access.log` và `nginx-error.log`, và người dùng gõ `!less ng` rồi nhấn Tab
- **THEN** prompt ghi `!less nginx-`, và danh sách gợi ý có hai file đó

#### Scenario: Nhận gợi ý bằng Enter
- **WHEN** danh sách gợi ý đang mở với `nginx-error.log` được chọn và người dùng nhấn Enter
- **THEN** prompt ghi `!less nginx-error.log `, danh sách đóng, và không lệnh nào chạy

#### Scenario: Tên lệnh
- **WHEN** người dùng gõ `!journalc` rồi nhấn Tab, và trên Device chỉ `journalctl` khớp
- **THEN** prompt ghi `!journalctl `

#### Scenario: Offline
- **WHEN** "prod-2" đang offline và người dùng nhấn Tab sau `!ls /va`
- **THEN** prompt không đổi

#### Scenario: Dòng lệnh `/` không đổi
- **WHEN** người dùng gõ `/res` rồi nhấn Tab
- **THEN** Tab hoàn thành tên Terminal Command như trước, không hỏi Device

## MODIFIED Requirements

### Requirement: Prompt ghi tên Device
Prompt của Terminal SHALL ghi tên Device mà lệnh sẽ chạy trên đó, ngay trước dấu nhắc. Khi đã biết thư mục hiện tại của Device đó, prompt SHALL ghi thư mục giữa tên Device và dấu nhắc, viết thư mục nhà là `~` và cắt ở giữa khi quá dài; thư mục đầy đủ SHALL hiện trong tooltip của prompt. Khi chưa biết thư mục hiện tại, prompt SHALL chỉ ghi tên Device. Khi Device đang mất kết nối, tên SHALL được ghi mờ kèm "(offline)" và prompt SHALL NOT ghi thư mục.

#### Scenario: Tên Device
- **WHEN** Terminal của Live Log Space theo dõi "prod-2" đang mở và chưa lệnh `!` nào chạy
- **THEN** prompt ghi "prod-2 ›"

#### Scenario: Thư mục hiện tại
- **WHEN** người dùng đã chạy `!cd /var/log` trên "prod-2"
- **THEN** prompt ghi "prod-2 /var/log ›"

#### Scenario: Thư mục nhà
- **WHEN** thư mục hiện tại của "prod-2" là `/home/deploy/app` và thư mục nhà là `/home/deploy`
- **THEN** prompt ghi "prod-2 ~/app ›"

#### Scenario: Hai Log Space, hai Device
- **WHEN** người dùng chuyển từ Log Space theo dõi "prod-2" sang Log Space theo dõi "stg-1" mà chưa chạy lệnh `!` nào trong Log Space đó
- **THEN** prompt ghi "stg-1 ›"

#### Scenario: Mất kết nối
- **WHEN** kết nối tới "prod-2" bị mất
- **THEN** prompt ghi "prod-2 (offline) ›" với tên mờ
