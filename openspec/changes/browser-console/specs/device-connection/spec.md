## ADDED Requirements

### Requirement: Chọn thứ để đọc ở Device không có Device Files
Tab của Device Serial, Telnet hoặc Browser đã kết nối SHALL hiện, ở chỗ của Shell và Device Files, đúng một phần chọn thứ để đọc theo Connection Type. Thanh dưới SHALL cho chọn Log Space (Live Log Space mới đặt tên theo Device, hoặc một Live Log Space đang mở của cùng Device) và có Follow. Không có "Open a copy".
- Serial: cổng của Device, vài dòng cuối nó in ra, và Follow.
- Telnet: ô lệnh, danh sách gồm Log Command và các lệnh gần đây, vài dòng cuối của lệnh đang chọn, và Follow.
- Browser: danh sách tab và ô URL Pattern (xem spec browser-console).

#### Scenario: Telnet
- **WHEN** "router-old" đã kết nối với Log Command `logread -f`, và người dùng mở tab của nó
- **THEN** tab hiện ô lệnh với `logread -f`, vài dòng cuối của nó và nút Follow, không có Shell hay dock

## MODIFIED Requirements

### Requirement: Bấm Device mở Settings, double click kết nối
Bấm một lần lên một Device trong dock Devices SHALL mở tab của Device ở Device Settings và SHALL NOT kết nối. Double click lên Device SHALL mở tab của Device ở Shell và, khi Device chưa kết nối hoặc đang mất kết nối, kết nối tới nó ngay, như `ssh` tới một server; Quick Connect SHALL làm như double click. Tooltip của dòng Device SHALL ghi hai thao tác này. Device chưa kết nối SHALL hiện "Not connected" kèm lỗi của lần thử gần nhất nếu có và nút Connect. Device đang kết nối SHALL hiện Shell ngay, như `ssh` trong một terminal: Shell in "Connecting to <tên>…" rồi từng bước (tới địa chỉ, đăng nhập); Sign-in Prompt (passphrase, mã xác minh) và câu hỏi tin host key lần đầu SHALL được in trong Shell và trả lời bằng cách gõ vào Shell rồi Enter (passphrase không hiện ra khi gõ, mã xác minh thì hiện; host key nhận yes/no); ⌃C trong Shell SHALL huỷ kết nối. Kết nối thất bại SHALL in lý do trong Shell kèm "Press Enter to try again", và Enter SHALL kết nối lại. Câu hỏi khi kết nối cho một Terminal Command chạy từ khu quản lý vẫn hỏi ở nơi lệnh chạy. Device đã kết nối SHALL hiện Shell và Files ngay. Với Serial, Telnet và Browser, những Connection Type không có Shell, double click SHALL mở tab ở phần chọn thứ để đọc thay cho Shell, và các bước kết nối, lỗi cùng nút thử lại SHALL hiện ở đó. Kết nối SHALL NOT tự theo dõi file nào (luật L28). Dòng Device trong dock SHALL NOT có nút ▶ Follow. Nút bánh răng ở status bar của tab Device SHALL chuyển qua lại giữa Device Settings và Shell cùng Files.

#### Scenario: Bấm một lần
- **WHEN** "nas" chưa kết nối và người dùng bấm một lần lên "nas" trong dock
- **THEN** tab "nas" mở ở Device Settings, và "nas" vẫn chưa kết nối

#### Scenario: Double click Device đang nghỉ
- **WHEN** "nas" chưa kết nối và người dùng double click "nas" trong dock
- **THEN** tab "nas" mở ở Shell, hiện "Connecting…", rồi hiện Shell và các file ở `/var/log/` khi đã kết nối, và chưa có gì được theo dõi

#### Scenario: Passphrase hỏi trong Shell
- **WHEN** "phungthi" cần passphrase của key khi kết nối
- **THEN** Shell của tab "phungthi" in "Passphrase of the key:", người dùng gõ passphrase (không hiện ra) rồi Enter, và Shell in "Connected." rồi dấu nhắc của server

#### Scenario: Host key lần đầu hỏi trong Shell
- **WHEN** "personal" kết nối lần đầu và host key chưa từng thấy
- **THEN** Shell in fingerprint và "Trust it and connect? (yes/no):"; gõ "yes" rồi Enter thì tiếp tục kết nối, gõ "no" thì không kết nối và Shell in "Not trusted."

#### Scenario: Double click Device đã kết nối
- **WHEN** "prod-2" đã kết nối và người dùng double click nó
- **THEN** tab "prod-2" mở ở Shell và Files, không kết nối lại

#### Scenario: Mất kết nối
- **WHEN** "prod-3" mất kết nối và người dùng mở nó
- **THEN** Files hiện danh sách lúc còn kết nối, kèm dải báo "Connection lost — retrying" và nút Retry now

#### Scenario: Bánh răng
- **WHEN** tab "prod-2" đang ở Shell và người dùng bấm nút bánh răng
- **THEN** tab hiện Device Settings, và bấm lần nữa thì trở lại Shell và Files

#### Scenario: Double click Device Browser
- **WHEN** "chrome-dev" chưa kết nối và người dùng double click nó
- **THEN** tab "chrome-dev" mở ở danh sách tab của trình duyệt, hiện "Connecting…", rồi hiện các tab đang mở, và không có Shell nào

### Requirement: Shell ở giữa, Files và Transfers ở dock phải
Tab của một Device SSH hoặc ADB đã kết nối SHALL có cùng layout với tab log: Device Shell ở giữa (như view log), và dock phải chạy hết chiều cao cửa sổ (như dock Filter, Columns, Highlights) với hai panel Device Files và Transfers, mỗi lần hiện đúng một panel. Hàng nút ở chân dock, thẳng hàng với status bar, SHALL có nút Files (⌘⌥1), Transfers (⌘⌥2, có chấm khi có Transfer đang chạy) và nút ẩn dock (⌘⌥B); bấm nút của panel đang hiện SHALL không làm gì. Dock ẩn thì Shell chiếm cả tab và nút hiện dock nằm ở góc phải status bar. Upload hay download SHALL NOT tự chuyển panel hay tự mở dock. Dock SHALL chỉ có khi Device đã kết nối và đang ở view Files, không có ở Settings. Device Shell SHALL là shell thật của Device: `ssh` với SSH, `adb shell` với ADB. Serial, Telnet và Browser SHALL NOT có Device Shell, dock hay Transfers: phần chọn thứ để đọc chiếm cả tab. Những gì Device Shell in ra SHALL NOT vào Log Space nào. Với SSH, Device Files SHALL có nút icon "Follow the Shell’s folder" trên thanh công cụ (mặc định bật): `cd` trong Shell thì Files chuyển theo.

#### Scenario: Chỉ cần Shell
- **WHEN** người dùng bấm nút ẩn dock ở chân dock của tab "prod-2"
- **THEN** dock ẩn, Shell chiếm cả tab, và nút hiện dock xuất hiện ở góc phải status bar

#### Scenario: Upload khi đang xem Files
- **WHEN** người dùng upload hai file từ panel Files
- **THEN** dock vẫn ở panel Files, nút Transfers có chấm, và status bar hiện "↑↓ 2 transfers"; bấm vào đó mở panel Transfers

#### Scenario: Tab của Device Serial
- **WHEN** "board-01" đã kết nối và người dùng mở tab của nó
- **THEN** tab chỉ có cổng, vài dòng cuối nó in và nút Follow, không có Shell, dock hay nút Transfers

### Requirement: Device Files
Device Files SHALL chỉ có với SSH và ADB. View Files SHALL có ô đường dẫn (ví dụ `/var/log/api/`; Device đã ghi trên tab và status bar), nút lên một thư mục, nút làm mới trên thanh công cụ, và danh sách tên, kích thước, giờ sửa. Gõ một thư mục SHALL chuyển tới đó; gõ một file SHALL tick nó; gõ một glob SHALL tick mọi file khớp và ghi rằng file khớp xuất hiện sau cũng được đọc. File nén SHALL ghi "archive" và chỉ mở được bằng "Open a copy". Thanh dưới, chỉ hiện khi đã tick, SHALL ghi những gì sẽ được đọc, cho chọn Log Space (Live Log Space mới đặt tên theo Device, hoặc một Live Log Space đang mở), và có Follow cùng "Open a copy" (Remote Copy vào Static Log Space). Với ADB, Device Files SHALL bắt đầu ở `/sdcard/` và luôn có dòng `logcat` ở đầu danh sách.

#### Scenario: Theo dõi hai file
- **WHEN** người dùng ở `/var/log/api/` của "prod-2", tick `app.log` và `worker.log`, chọn "New Live Log Space “prod-2”" rồi bấm Follow
- **THEN** Live Log Space "prod-2" được tạo, theo dõi hai file đó, và Files báo đã theo dõi gì cùng nút Open Log Space

#### Scenario: Gõ glob
- **WHEN** người dùng gõ `/var/log/api/*.log`
- **THEN** `app.log`, `worker.log`, `access.log` được tick, `app.log.1` và `app.log.2.gz` mờ đi, và thanh dưới ghi "3 files now, and new ones that match"

### Requirement: Chọn Connection Type trong tab Device
Tab Device SHALL có mục "Connect with" với năm lựa chọn SSH, ADB, Serial, Telnet, Browser, và SHALL chỉ hiện các mục của kiểu đang chọn. Device mới SHALL mặc định là SSH; Device import từ `~/.ssh/config` SHALL là SSH. Đổi kiểu SHALL NOT tự theo dõi gì (luật L28), và Live Log Space đang đọc Device đó SHALL giữ các dòng đã có.

#### Scenario: Đổi sang ADB
- **WHEN** người dùng mở tab Device của "tv-box" và chọn ADB
- **THEN** các mục Address, Sign in, Route của SSH ẩn đi; mục Device (USB/Wi-Fi) và Logcat hiện ra; chưa có gì được kết nối

#### Scenario: Đổi sang Browser
- **WHEN** người dùng mở tab Device mới và chọn Browser
- **THEN** chỉ còn host, cổng (9222), đường dẫn trình duyệt và nút "Open a browser"

### Requirement: Device Serial
Device Serial SHALL có cổng (chọn từ các cổng đang thấy), baud rate (mặc định 115200), data bits, parity, stop bits, flow control (mặc định 8N1, không flow control), kiểu xuống dòng (mặc định Auto) và bảng mã (mặc định UTF-8). Dòng không có thời gian SHALL lấy thời gian nhận được khi tuỳ chọn đó bật (mặc định bật), để dòng vẫn xếp được trên timeline cùng file khác. Khi cổng đang bị app khác mở, hệ thống SHALL báo cổng đang bận thay vì treo.

#### Scenario: Board không in giờ
- **WHEN** "board-01" in `boot ok` không kèm giờ lúc 10:42:07
- **THEN** dòng đó có thời gian 10:42:07 và nằm đúng chỗ trên timeline của Log Space

#### Scenario: Cổng bận
- **WHEN** một terminal khác đang mở `/dev/tty.usbserial-1410` và người dùng bấm "board-01" trong dock
- **THEN** tab của "board-01" báo cổng đang bị app khác dùng thay vì "Port open", và chưa có Live Log Space nào được tạo

### Requirement: Device Telnet
Device Telnet SHALL có host, cổng (mặc định 23), user và password để trả lời lời nhắc đăng nhập, và Log Command (ví dụ `logread -f`). Tab SHALL luôn hiện lời cảnh báo Telnet gửi password và mọi dòng không mã hoá. Password SHALL được lưu như password của Device SSH.

#### Scenario: Không có Log Command
- **WHEN** "router-old" không có Log Command và người dùng mở tab của nó
- **THEN** ô lệnh trống, Follow mờ đi cho tới khi người dùng gõ hoặc chọn một lệnh

### Requirement: Test theo Connection Type
Nút Test trong tab Device SHALL thử đúng kiểu đang chọn và SHALL báo kết quả bằng một câu: SSH đăng nhập và liệt kê thư mục; ADB tìm thấy máy và Logcat trả lời; Serial mở cổng và đọc vài dòng; Telnet đăng nhập và chạy Log Command; Browser trả lời ở cổng, là Chromium, và liệt kê các tab. Test SHALL NOT tạo Live Log Space.

#### Scenario: Test Serial
- **WHEN** người dùng bấm Test ở "board-01"
- **THEN** hệ thống báo "Opened /dev/tty.usbserial-1410 at 115200 and read 12 lines in 3 s." và không có Live Log Space mới

#### Scenario: Test Browser
- **WHEN** người dùng bấm Test ở "edge-local" khi Edge đang mở 3 tab với cổng 9222
- **THEN** hệ thống báo "Edge 131 at 127.0.0.1:9222, 3 tabs open." và không có Live Log Space mới
