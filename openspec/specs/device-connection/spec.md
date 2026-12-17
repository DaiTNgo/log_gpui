# device-connection Specification

## Purpose
Mỗi Device có đúng một Connection Type: SSH, ADB, Serial, Telnet hoặc Browser. Tab Device đổi theo kiểu đã chọn và chỉ giữ cách tới Device, không giữ danh sách file cần đọc (luật L27).
## Requirements
### Requirement: Danh sách Devices phẳng
Dock Devices SHALL liệt kê mọi Device thành một danh sách phẳng xếp theo tên, mỗi Device một dòng với icon theo Connection Type, chấm trạng thái, tên và địa chỉ ngắn của nó; trạng thái kết nối đầy đủ (connected, connecting, connection lost, lỗi của lần thử gần nhất) SHALL nằm ở tooltip của dòng. Danh sách SHALL NOT có Device Group, thư mục hay dòng lồng bên dưới một Device (kể cả các Log Space đang đọc Device đó). Trên danh sách SHALL có ô lọc theo tên, địa chỉ, Connection Type hoặc tag; không khớp Device nào thì SHALL ghi "No Device matches" kèm chữ đã gõ. Settings của Device SHALL có Tags và SHALL NOT có ô chọn group.

#### Scenario: Mở dock Devices
- **WHEN** người dùng có 12 Device, trong đó 4 Device mang tag "prod"
- **THEN** dock hiện 12 dòng ngang hàng theo tên, không có dòng nhóm "prod" nào

#### Scenario: Lọc theo tag và kiểu
- **WHEN** người dùng gõ "lab adb" vào ô lọc
- **THEN** chỉ còn "pixel-7" và "tv-box"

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

### Requirement: Tab Device gọn như một app terminal
Tab Device SHALL NOT có thanh nào ở trên Files và Shell. Status bar ở đáy cửa sổ SHALL đổi theo tab: với tab Device nó SHALL chỉ có chấm trạng thái, trạng thái kết nối (ví dụ "Connected · 38 ms"), địa chỉ kèm user, "↑↓ N transfers" khi có Transfer đang chạy mà panel Transfers không hiện, nút Connect / Disconnect / Cancel, nút bánh răng, và nút hiện dock phải chỉ khi dock đang ẩn; nó SHALL NOT hiện gì của Log Space (số ERROR/WARN, trạng thái Live, Log Format, Follow, Pause, Terminal, Inspector, dock phải). Tên Device đã có trên tab nên SHALL NOT lặp lại trong tab. Tab Device SHALL NOT có breadcrumb, header lớn có icon, hay nút chuyển view Files / Settings. Panel Files SHALL NOT có tiêu đề với SSH và ADB, SHALL có thanh công cụ chỉ gồm icon (tên ở tooltip), và SHALL NOT có dòng hướng dẫn trừ khi đang gõ glob hoặc với Serial và Telnet. Shell SHALL NOT có thanh tiêu đề; Copy, Paste, Clear và New Shell nằm ở menu chuột phải. Thanh dưới của Files SHALL chỉ hiện khi đã tick ít nhất một thứ.

#### Scenario: Mở prod-2
- **WHEN** "prod-2" đã kết nối và người dùng mở tab của nó
- **THEN** Files bắt đầu ngay dưới thanh tab với thanh icon và ô đường dẫn, không có tên "prod-2" lặp lại; Shell ở giữa và Files ở dock phải; status bar ghi "● Connected · 38 ms  deploy@10.20.4.12:22" với Disconnect và bánh răng, và không có "412", "Spring Boot" hay nút Terminal của Log Space

#### Scenario: Chưa tick gì
- **WHEN** người dùng vào một thư mục chưa tick file nào
- **THEN** không có thanh Follow ở dưới Files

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

### Requirement: Upload và download
Với SSH và ADB, Device Files SHALL có Upload và Download (icon kèm chữ), New folder, New file và Delete (icon) trên thanh công cụ. Mỗi dòng SHALL có menu ⋯ gồm Follow in a Log Space, Open a copy, Download, Download to…, Rename…, Copy path, Delete…; với thư mục có thêm Open in Shell. Đổi quyền file SHALL làm trong Shell (`chmod`), Files không có hộp Permissions. Thả file hoặc thư mục từ máy vào danh sách SHALL upload chúng vào thư mục đang xem, thư mục thì upload cả cây. Download SHALL lưu vào Download folder (mặc định `~/Downloads`, đổi được trong Settings) trừ khi chọn Download to…. Upload và Download to… SHALL hỏi khi tên đích đã có. Delete SHALL hỏi trước khi xoá, và xoá thư mục thì xoá cả bên trong. Với ADB, upload và download SHALL là `adb push` và `adb pull`, và SHALL có nút cài APK. Mỗi Transfer SHALL hiện trong panel Transfers với chiều, tên, tiến độ và tốc độ, có thể huỷ khi đang chạy, có nút × để bỏ một dòng, và "Clear finished" SHALL bỏ các Transfer đã xong. Mỗi Device SHALL chạy cùng lúc nhiều nhất "Files copied at once" file (mặc định 4), các file còn lại ghi "Waiting". Một thư mục SHALL là một dòng Transfer có tiến độ tổng.

#### Scenario: Upload bằng cách thả file
- **WHEN** người dùng thả `build.tar.gz` và `config.yaml` lên Files của "prod-2" đang ở `/var/log/api/`
- **THEN** hai Transfer lên `prod-2:/var/log/api/` hiện ra và chạy

#### Scenario: Tải file log cũ về máy
- **WHEN** người dùng chọn ⋯ › Download ở `app.log.1`
- **THEN** file được lưu vào `~/Downloads/app.log.1` và Transfer ghi "Saved"

#### Scenario: Upload nhiều hơn bốn file
- **WHEN** người dùng thả 6 file lên Files
- **THEN** 4 Transfer chạy, 2 Transfer ghi "Waiting"

### Requirement: Device Files
Device Files SHALL chỉ có với SSH và ADB. View Files SHALL có ô đường dẫn (ví dụ `/var/log/api/`; Device đã ghi trên tab và status bar), nút lên một thư mục, nút Home và nút làm mới trên thanh công cụ, và danh sách tên, kích thước, giờ sửa, sắp xếp được theo từng cột, cùng các cột Permissions và Owner bật được. Gõ một thư mục rồi Enter SHALL chuyển tới đó; gõ một file SHALL chọn nó; gõ một glob SHALL chọn mọi file khớp và ghi rằng file khớp xuất hiện sau cũng được đọc. Click SHALL chọn một dòng, double-click SHALL mở thư mục hoặc Open a copy file (xem device-files-browse). File nén SHALL ghi "archive" và chỉ mở được bằng "Open a copy". Thanh dưới SHALL ghi những gì sẽ được đọc (chỉ các file đã chọn; thư mục đã chọn chỉ để download, delete hoặc permissions), cho chọn Log Space (Live Log Space mới đặt tên theo Device, hoặc một Live Log Space đang mở), và có Follow cùng "Open a copy" (Remote Copy vào Static Log Space). Với ADB, Device Files SHALL bắt đầu ở `/sdcard/` và luôn có dòng `logcat` ở đầu danh sách.

#### Scenario: Theo dõi hai file
- **WHEN** người dùng ở `/var/log/api/` của "prod-2", chọn `app.log` rồi Cmd-click `worker.log`, chọn "New Live Log Space “prod-2”" rồi bấm Follow
- **THEN** Live Log Space "prod-2" được tạo, theo dõi hai file đó, và Files báo đã theo dõi gì cùng nút Open Log Space

#### Scenario: Gõ glob
- **WHEN** người dùng gõ `/var/log/api/*.log`
- **THEN** `app.log`, `worker.log`, `access.log` được chọn, `app.log.1` và `app.log.2.gz` mờ đi, và thanh dưới ghi "3 files now, and new ones that match"

#### Scenario: Thư mục chọn cùng file
- **WHEN** người dùng chọn thư mục `old/` và `app.log` rồi bấm Follow
- **THEN** chỉ `app.log` được theo dõi

### Requirement: Chọn Connection Type trong tab Device
Tab Device SHALL có mục "Connect with" với năm lựa chọn SSH, ADB, Serial, Telnet, Browser, và SHALL chỉ hiện các mục của kiểu đang chọn. Device mới SHALL mặc định là SSH; Device import từ `~/.ssh/config` SHALL là SSH. Đổi kiểu SHALL NOT tự theo dõi gì (luật L28), và Live Log Space đang đọc Device đó SHALL giữ các dòng đã có.

#### Scenario: Đổi sang ADB
- **WHEN** người dùng mở tab Device của "tv-box" và chọn ADB
- **THEN** các mục Address, Sign in, Route của SSH ẩn đi; mục Device (USB/Wi-Fi) và Logcat hiện ra; chưa có gì được kết nối

#### Scenario: Đổi sang Browser
- **WHEN** người dùng mở tab Device mới và chọn Browser
- **THEN** chỉ còn host, cổng (9222), đường dẫn trình duyệt và nút "Open a browser"

### Requirement: Device ADB
Device ADB SHALL kết nối qua USB hoặc Wi-Fi. Với USB, tab Device SHALL liệt kê các máy `adb devices` đang thấy, mỗi máy có tên, serial và trạng thái; máy "Unauthorized" SHALL kèm lời nhắc mở khoá máy và cho phép USB debugging. Với Wi-Fi, tab SHALL có địa chỉ, cổng (mặc định 5555) và "Pair with code…" cho Wireless debugging (Android 11+). Mục Logcat SHALL cho tick các buffer main, system, crash, events, radio (mặc định main, system, crash) và một ô package tuỳ chọn để chỉ đọc một app. Mỗi dòng Logcat SHALL giữ thời gian, level, tag và process của chính nó.

#### Scenario: Máy chưa cho phép
- **WHEN** Galaxy Tab cắm USB nhưng chưa cho phép USB debugging
- **THEN** danh sách hiện nó là "Unauthorized — allow on the device" và Test báo cần cho phép trên máy

#### Scenario: Chỉ một app
- **WHEN** người dùng gõ package `com.example.shop` trong Settings của "pixel-7", rồi tick `logcat` trong Files và bấm Follow
- **THEN** chỉ các dòng Logcat của process app đó được theo dõi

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

### Requirement: Dock Devices khi chưa có Device
Khi chưa có Device nào, dock Devices SHALL ghi "No Devices yet" kèm một câu nói Device là gì (SSH, ADB, Serial hoặc Telnet) và nút Add Device…. Nếu `~/.ssh/config` có host chưa lưu, gợi ý Import SHALL hiện ngay bên dưới; import xong thì danh sách Device thay cho dòng trống.

#### Scenario: Import từ trang mở đầu
- **WHEN** người dùng bấm "Import 5 hosts from ~/.ssh/config" trên trang mở đầu
- **THEN** dock Devices mở với 5 Device vừa import, và trang mở đầu vẫn còn vì chưa có Log Space nào

### Requirement: Device Variables
Tab Device SHALL cho thêm, sửa và xoá Device Variable, mỗi biến có tên và giá trị, với mọi Connection Type. Tên SHALL là chữ, số và `_`, và SHALL NOT trùng `device` hay `user`. Device Variable SHALL được lưu cùng Device, nên có ở mọi Project; nó SHALL NOT là biến môi trường của shell trên Device.

#### Scenario: Thêm biến
- **WHEN** người dùng thêm `log_dir = /srv/api/logs` cho "prod-2"
- **THEN** mọi Terminal Command chạy trong Live Log Space của prod-2 thay `{log_dir}` bằng `/srv/api/logs`

### Requirement: Menu chuột phải của dòng Device
Chuột phải lên một Device trong dock Devices SHALL mở menu gồm đúng ba mục, theo thứ tự: "Duplicate", "Copy address" và "Delete Device…". Menu SHALL NOT có mục kết nối, ngắt kết nối hay mở Settings. Chuột phải SHALL NOT mở tab của Device và SHALL NOT kết nối.

"Duplicate" SHALL tạo một Device mới có cùng Connection Type, địa chỉ, user, cách đăng nhập, tags và các cài đặt khác của Device gốc, với tên là tên gốc thêm " copy" (thêm số khi tên đó đã có), rồi mở tab của Device mới ở Device Settings mà không kết nối. Mật khẩu và passphrase đã lưu của Device gốc SHALL NOT được chép sang Device mới.

"Copy address" SHALL chép địa chỉ đầy đủ của Device vào clipboard và báo đã chép.

"Delete Device…" SHALL hỏi lại ngay trên dòng Device, bằng cùng câu hỏi với mục Remove của Device Settings, với nút Delete và Cancel. Delete SHALL xoá Device với cùng kết quả như xoá từ Device Settings: tab của Device đóng nếu đang mở, và Log Space đang đọc Device giữ các dòng đã có. Cancel hoặc Esc SHALL để Device nguyên như cũ.

#### Scenario: Mở menu
- **WHEN** người dùng chuột phải "prod-2" trong dock Devices
- **THEN** menu có "Duplicate", "Copy address" và "Delete Device…", không có Connect, Disconnect hay Settings, và tab "prod-2" không mở

#### Scenario: Duplicate
- **WHEN** người dùng chọn "Duplicate" trên "prod-2" (SSH, `deploy@10.20.4.12:22`, tag "prod")
- **THEN** dock có thêm "prod-2 copy" với cùng địa chỉ, user và tag, tab của nó mở ở Device Settings, và nó chưa kết nối

#### Scenario: Duplicate lần hai
- **WHEN** "prod-2 copy" đã có và người dùng chọn "Duplicate" trên "prod-2" lần nữa
- **THEN** Device mới có tên khác với "prod-2 copy"

#### Scenario: Không chép mật khẩu
- **WHEN** "prod-2" có mật khẩu lưu trong Keychain và người dùng kết nối "prod-2 copy" lần đầu
- **THEN** app hỏi mật khẩu cho "prod-2 copy"

#### Scenario: Copy address
- **WHEN** người dùng chọn "Copy address" trên "prod-2"
- **THEN** clipboard là `deploy@10.20.4.12:22` và status bar báo đã chép

#### Scenario: Delete rồi Cancel
- **WHEN** người dùng chọn "Delete Device…" trên "nas" rồi bấm Cancel
- **THEN** "nas" vẫn còn trong dock

#### Scenario: Delete
- **WHEN** người dùng chọn "Delete Device…" trên "nas" đang mở tab, rồi bấm Delete
- **THEN** "nas" biến khỏi dock và tab của nó đóng

#### Scenario: Device đang được theo dõi
- **WHEN** Live Log Space "api-prod" đang đọc "prod-2" và người dùng xoá "prod-2" từ menu
- **THEN** "api-prod" vẫn còn với các dòng đã có

### Requirement: Chọn thứ để đọc ở Device không có Device Files
Tab của Device Serial, Telnet hoặc Browser đã kết nối SHALL hiện, ở chỗ của Shell và Device Files, đúng một phần chọn thứ để đọc theo Connection Type. Thanh dưới SHALL cho chọn Log Space (Live Log Space mới đặt tên theo Device, hoặc một Live Log Space đang mở của cùng Device) và có Follow. Không có "Open a copy".
- Serial: cổng của Device, vài dòng cuối nó in ra, và Follow.
- Telnet: ô lệnh, danh sách gồm Log Command và các lệnh gần đây, vài dòng cuối của lệnh đang chọn, và Follow.
- Browser: danh sách tab và ô URL Pattern (xem spec browser-console).

#### Scenario: Telnet
- **WHEN** "router-old" đã kết nối với Log Command `logread -f`, và người dùng mở tab của nó
- **THEN** tab hiện ô lệnh với `logread -f`, vài dòng cuối của nó và nút Follow, không có Shell hay dock

