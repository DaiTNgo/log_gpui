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
Prompt của Terminal SHALL ghi tên Device mà lệnh sẽ chạy trên đó, ngay trước dấu nhắc. Khi đã biết thư mục hiện tại của shell riêng trên Device đó, prompt SHALL ghi thư mục giữa tên Device và dấu nhắc, viết thư mục nhà là `~` và cắt ở giữa khi quá dài; thư mục đầy đủ SHALL hiện trong tooltip của prompt. Thư mục SHALL vẫn được ghi sau khi shell riêng chết, cho tới khi shell mới báo thư mục khác. Khi chưa biết thư mục, prompt SHALL chỉ ghi tên Device. Khi Device đang mất kết nối, tên SHALL được ghi mờ kèm "(offline)", và chữ của prompt (cả thư mục) SHALL giữ nguyên để ô nhập không xê dịch.

#### Scenario: Tên Device
- **WHEN** Terminal của Live Log Space theo dõi "prod-2" đang mở và chưa lệnh `!` nào chạy
- **THEN** prompt ghi "prod-2 ›"

#### Scenario: Thư mục hiện tại
- **WHEN** người dùng đã chạy `!cd /var/log` trên "prod-2"
- **THEN** prompt ghi "prod-2 /var/log ›"

#### Scenario: Thư mục nhà
- **WHEN** shell riêng của "prod-2" ở `/home/deploy/app` và thư mục nhà là `/home/deploy`
- **THEN** prompt ghi "prod-2 ~/app ›"

#### Scenario: Hai Log Space, hai Device
- **WHEN** người dùng chuyển từ Log Space theo dõi "prod-2" sang Log Space theo dõi "stg-1" mà chưa chạy lệnh `!` nào trong Log Space đó
- **THEN** prompt ghi "stg-1 ›"

#### Scenario: Mất kết nối
- **WHEN** kết nối tới "prod-2" bị mất
- **THEN** prompt ghi "prod-2 (offline) ›" với tên mờ

#### Scenario: Mất kết nối khi đã biết thư mục
- **WHEN** prompt đang ghi "prod-2 /var/log ›" và kết nối tới "prod-2" bị mất
- **THEN** prompt vẫn ghi "/var/log", tên mờ, và ô nhập không xê dịch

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

### Requirement: Mỗi Device một shell riêng của Terminal
Dòng `!` đầu tiên chạy trên một Device trong Terminal của một Live Log Space SHALL mở một shell riêng của Terminal trên Device đó. Mọi dòng `!` sau trên Device đó, trong Terminal đó, SHALL chạy trong chính shell ấy. Vì vậy thư mục hiện tại, biến môi trường, `export`, `source`, alias, function và tuỳ chọn của shell SHALL còn ở các lệnh sau như trong một shell đang mở. Mỗi Device của một Log Space nhiều Device SHALL có shell riêng của nó.

Shell riêng SHALL nạp file rc của user như một shell đăng nhập interactive. Những gì shell in ra lúc khởi động SHALL NOT hiện trong console. Dòng gõ trong Terminal SHALL NOT được ghi vào file history trên Device. Shell riêng SHALL chạy trên một pseudo-terminal (PTY) như Device Shell, nên lệnh thấy stdin và stdout là terminal (màu, `[ -t 1 ]`, chương trình hỏi lại). Pager của shell riêng SHALL là `cat` (`PAGER`, `GIT_PAGER`, `SYSTEMD_PAGER`, `MANPAGER`), để lệnh như `git log` không dừng chờ phím.

Trong khi một dòng `!` đang chạy trong shell riêng, prompt SHALL ghi tên chương trình lệnh đó chạy (ví dụ `docker ›`), và dòng gõ vào ô nhập rồi Enter SHALL được gửi cho lệnh đó làm input (kèm xuống dòng; một dấu `!` ở đầu dòng SHALL bị bỏ, `!!` gửi một dấu `!`, để `!ls` gõ cho một shell mà lệnh mở, như `docker exec -it … sh`, chạy `ls`), SHALL NOT chạy như lệnh mới, và SHALL NOT vào lịch sử ↑↓. Console SHALL chỉ hiện những gì terminal của Device in lại: dòng trả lời thường được in lại, còn mật khẩu (khi chương trình tắt echo, như `sudo`) SHALL NOT hiện. Output của lệnh SHALL NOT tách stdout và stderr.

Shell riêng SHALL sống cho tới khi Log Space bị đóng hoặc app thoát, và hệ thống SHALL NOT ghi state của nó ra file. Khi shell riêng đã chết (mất kết nối, lệnh `exit`, bị giết khi Stop), dòng `!` kế tiếp trên Device đó SHALL mở shell mới ở thư mục cuối cùng của shell cũ, và console SHALL ghi "Shell restarted on `<device>`; variables and aliases were lost" trước output của lệnh. Khi thư mục đó không còn, shell mới SHALL bắt đầu ở thư mục đăng nhập và dòng ghi SHALL nói thêm điều đó. Hệ thống SHALL NOT chạy lại lệnh nào khi mở shell mới.

Terminal Command (kể cả bước shell trong script của nó) SHALL NOT chạy trong shell riêng và SHALL NOT thấy state của nó. Khi shell đăng nhập của Device không theo cú pháp POSIX (fish, csh), khi shell không khởi động xong trong 10 giây, hoặc khi Device từ chối mở thêm session, mỗi dòng `!` SHALL chạy riêng như không có shell riêng, và console SHALL ghi lý do. Khi shell không mở được, hệ thống SHALL NOT thử mở lại trong 1 phút, nên các dòng `!` sau chạy riêng ngay mà không chờ. Exit status, output và số dòng lệnh gây ra SHALL như khi lệnh chạy riêng.

#### Scenario: cd rồi lệnh sau
- **WHEN** trong Terminal của "api-prod" (Device "prod-2") người dùng chạy `!cd /var/log` rồi `!ls`
- **THEN** `!ls` liệt kê nội dung `/var/log` trên "prod-2"

#### Scenario: Biến môi trường được giữ
- **WHEN** người dùng chạy `!export LEVEL=debug` rồi `!echo $LEVEL`
- **THEN** console ghi `debug`

#### Scenario: venv
- **WHEN** người dùng chạy `!source ~/app/venv/bin/activate` rồi `!which python`
- **THEN** console ghi `~/app/venv/bin/python` ở dạng đường dẫn đầy đủ

#### Scenario: Alias gõ trong Terminal
- **WHEN** người dùng chạy `!alias ll='ls -la'` rồi `!ll`
- **THEN** `!ll` chạy `ls -la`

#### Scenario: Alias trong file rc
- **WHEN** `~/.bashrc` của user trên "prod-2" định nghĩa `alias logs='cd /srv/api/logs'` và người dùng chạy `!logs` rồi `!pwd`
- **THEN** console ghi `/srv/api/logs`

#### Scenario: Lệnh hỏi lại
- **WHEN** người dùng chạy `!read -r x; echo "got:$x"`, rồi gõ `hello` và Enter trong lúc lệnh đang chạy
- **THEN** console ghi `hello` rồi `got:hello`, lệnh kết thúc, và `hello` không có trong lịch sử ↑↓

#### Scenario: Mật khẩu sudo
- **WHEN** người dùng chạy `!sudo systemctl restart api`, `sudo` hỏi mật khẩu, và người dùng gõ mật khẩu rồi Enter
- **THEN** console ghi câu hỏi của `sudo` nhưng không ghi mật khẩu, và mật khẩu không có trong lịch sử ↑↓

#### Scenario: Lệnh thấy terminal
- **WHEN** người dùng chạy `![ -t 1 ] && echo tty`
- **THEN** console ghi `tty`

#### Scenario: Pager
- **WHEN** người dùng chạy `!git log -3` trong một repo trên Device
- **THEN** console ghi ba commit và lệnh kết thúc mà không chờ phím

#### Scenario: Hai Device trong một Log Space
- **WHEN** Log Space theo dõi "prod-1" và "prod-2", người dùng chạy `!cd /srv` trên "prod-1", rồi chọn một dòng của "prod-2" và chạy `!pwd`
- **THEN** console ghi thư mục đăng nhập trên "prod-2", và shell của "prod-1" vẫn ở `/srv`

#### Scenario: Kết nối lại
- **WHEN** shell của "prod-2" ở `/var/log` và có `LEVEL=debug`, kết nối bị mất rồi có lại, và người dùng chạy `!pwd; echo "[$LEVEL]"`
- **THEN** console ghi "Shell restarted on prod-2; variables and aliases were lost", rồi `/var/log`, rồi `[]`

#### Scenario: exit
- **WHEN** người dùng chạy `!exit` rồi `!pwd`
- **THEN** `!pwd` chạy trong shell mới, ở thư mục của shell cũ, kèm dòng báo shell đã khởi động lại

#### Scenario: Mở lại app
- **WHEN** người dùng thoát app, mở lại "api-prod" và chạy `!pwd`
- **THEN** console ghi thư mục đăng nhập trên "prod-2", không có dòng báo khởi động lại

#### Scenario: Terminal Command không thấy state
- **WHEN** shell riêng ở `/var/log` có `LEVEL=debug`, và người dùng chạy Terminal Command `/where` có script `pwd; echo "[$LEVEL]"`
- **THEN** console ghi thư mục đăng nhập rồi `[]`, và shell riêng vẫn ở `/var/log` với `LEVEL=debug`

#### Scenario: History trên Device
- **WHEN** người dùng chạy `!echo secret-token` rồi mở Device Shell của "prod-2" và xem `~/.bash_history`
- **THEN** file đó không có `echo secret-token`

#### Scenario: Shell fish
- **WHEN** shell đăng nhập của "edge-1" là fish và người dùng chạy `!cd /tmp` rồi `!pwd`
- **THEN** console ghi một lần rằng shell của "edge-1" không được hỗ trợ và không gì được giữ, và `!pwd` ghi thư mục đăng nhập

#### Scenario: Exit status
- **WHEN** người dùng chạy `!cd /var/log && false`
- **THEN** dòng kết quả báo lệnh thất bại, và shell riêng ở `/var/log`

### Requirement: Stop trong shell riêng
Stop (nút Stop hoặc ⌃C) khi một dòng `!` đang chạy trong shell riêng SHALL gửi ⌃C qua terminal của shell, như khi nhấn ⌃C trong Device Shell. Khi shell trở về chờ lệnh trong 2 giây, shell riêng SHALL còn nguyên cùng state của nó. Khi shell chưa trở về sau 2 giây (chương trình bỏ qua ⌃C), hệ thống SHALL giết shell riêng, prompt SHALL trở lại ngay, và dòng `!` kế tiếp SHALL mở shell mới như khi shell đã chết. Output về sau khi Stop SHALL NOT vào console.

#### Scenario: Stop một chương trình
- **WHEN** shell riêng có `LEVEL=debug`, người dùng chạy `!tail -f /var/log/syslog` rồi nhấn Stop, rồi chạy `!echo $LEVEL`
- **THEN** `tail` dừng, và `!echo $LEVEL` ghi `debug` mà không có dòng báo khởi động lại

#### Scenario: Stop một vòng lặp trong shell
- **WHEN** shell riêng có `LEVEL=debug`, người dùng chạy `!while true; do :; done` rồi nhấn Stop, rồi chạy `!echo $LEVEL`
- **THEN** vòng lặp dừng, và `!echo $LEVEL` ghi `debug` mà không có dòng báo khởi động lại

#### Scenario: Stop một chương trình bỏ qua ⌃C
- **WHEN** người dùng chạy `!trap '' INT; sleep 600` rồi nhấn Stop
- **THEN** sau tối đa khoảng 2 giây prompt trở lại, và lệnh `!` kế tiếp có dòng "Shell restarted on prod-2; variables and aliases were lost"

### Requirement: Tab hoàn thành dòng shell
Khi dòng trong prompt bắt đầu bằng `!`, Tab SHALL hoàn thành từ cuối của dòng bằng cách hỏi Device mà dòng sẽ chạy trên đó. Khi shell riêng của Device đó đang rảnh, hệ thống SHALL hỏi trong chính shell ấy, nên alias, function, `PATH` và thư mục hiện tại của nó được tính. Khi shell riêng đang chạy lệnh hoặc chưa được mở, hệ thống SHALL hỏi riêng trong thư mục cuối cùng đã biết của shell đó, và SHALL NOT mở shell riêng chỉ để hoàn thành.

Từ ở vị trí lệnh (từ đầu tiên, và từ đầu tiên sau `|`, `;`, `&&`, `||` hoặc `sudo`) mà không chứa `/` SHALL được hoàn thành thành tên lệnh, alias hoặc function. Các từ khác SHALL được hoàn thành thành đường dẫn (tương đối theo thư mục hiện tại, tuyệt đối, hoặc bắt đầu bằng `~/`). File ẩn SHALL chỉ được gợi ý khi từ bắt đầu bằng `.`.

Một kết quả: hệ thống SHALL thay từ cuối bằng kết quả, kèm `/` nếu là thư mục hoặc một dấu cách nếu không phải. Nhiều kết quả: hệ thống SHALL điền phần chung dài nhất và SHALL mở danh sách gợi ý; trong danh sách, ↑↓ SHALL chọn, Tab và Enter SHALL nhận gợi ý đang chọn (Enter SHALL NOT chạy dòng), Esc SHALL đóng danh sách, và gõ tiếp SHALL lọc danh sách. Không có kết quả, Device offline, hoặc Device không trả lời trong 2 giây: hệ thống SHALL NOT đổi dòng. Kết quả về sau khi người dùng đã sửa dòng SHALL bị bỏ. Tên có dấu cách hoặc ký tự đặc biệt của shell SHALL được escape khi điền. Hoàn thành SHALL NOT đổi state của shell riêng. Tab SHALL NOT đưa focus ra khỏi ô nhập.

#### Scenario: Một thư mục khớp
- **WHEN** người dùng gõ `!tail -f /var/lo` rồi nhấn Tab, và trên Device chỉ `/var/log` khớp
- **THEN** prompt ghi `!tail -f /var/log/`

#### Scenario: Đường dẫn tương đối theo shell riêng
- **WHEN** shell riêng ở `/var/log`, người dùng gõ `!less sys` rồi nhấn Tab, và chỉ có file `syslog` khớp
- **THEN** prompt ghi `!less syslog ` (có dấu cách cuối)

#### Scenario: Nhiều kết quả
- **WHEN** shell riêng ở `/var/log`, có `nginx-access.log` và `nginx-error.log`, và người dùng gõ `!less ng` rồi nhấn Tab
- **THEN** prompt ghi `!less nginx-`, và danh sách gợi ý có hai file đó

#### Scenario: Nhận gợi ý bằng Enter
- **WHEN** danh sách gợi ý đang mở với `nginx-error.log` được chọn và người dùng nhấn Enter
- **THEN** prompt ghi `!less nginx-error.log `, danh sách đóng, và không lệnh nào chạy

#### Scenario: Alias của shell riêng
- **WHEN** người dùng đã chạy `!alias tailapi='tail -f /srv/api/app.log'`, rồi gõ `!taila` và nhấn Tab
- **THEN** prompt ghi `!tailapi `

#### Scenario: Offline
- **WHEN** "prod-2" đang offline và người dùng nhấn Tab sau `!ls /va`
- **THEN** prompt không đổi

#### Scenario: Dòng lệnh `/` không đổi
- **WHEN** người dùng gõ `/res` rồi nhấn Tab
- **THEN** Tab hoàn thành tên Terminal Command như trước, không hỏi Device

