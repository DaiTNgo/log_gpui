## ADDED Requirements

### Requirement: Add Device mở dialog dùng chung form Settings
Add Device… SHALL mở một dialog ở giữa cửa sổ, trên một lớp phủ mờ, từ mọi nơi có nó: nút Add Device của dock trái, menu ▾ của dock Devices, dock Devices khi chưa có Device, trang mở đầu và Command Palette (lệnh `devices.add` không kèm `name`). Dialog SHALL chứa đúng form của Device Settings, một form dùng chung cho tạo và sửa: cùng các mục (Connect with, Address, Sign in, Route, Browser, ADB, Default Logs, Variables, Tags, Agents), cùng các trường và cùng luật. Khác nhau chỉ ở khung: Dialog có đầu ghi "Add Device" và chân có Cancel và Add, SHALL NOT có Remove và SHALL NOT có mục Source / Refresh from config; Settings trong tab Device giữ Save / Revert, Source và Remove. Đầu và chân SHALL cố định, thân form SHALL cuộn. Bên trái thân form SHALL có một mục lục các mục (cột hẹp, Connection · Sign in · Route · Default Logs · Variables · Tags · Agents; chỉ liệt kê các mục mà kiểu đang chọn có, Browser và ADB có mục riêng của chúng): bấm một mục SHALL cuộn thân form tới mục đó, mục đang nằm trong khung nhìn SHALL được đánh dấu bằng màu nhấn và đổi theo khi thân form cuộn; không mục nào bị ẩn hay thu gọn. Settings của Device (tab Device) SHALL có cùng mục lục ở bên trái form; thẻ rộng thêm bằng cột đó (680 + 140 pt) và co lại theo cửa sổ hẹp.

Dialog SHALL mở với SSH được chọn và Name để trống; "Connect with" đổi kiểu ngay trong dialog (Serial và Telnet vẫn mờ "not built yet"). Danh sách máy adb đang thấy, "Pair with code…" và các nút Open a browser, Test của Browser SHALL dùng được trong dialog như trong Settings. Bấm một dòng máy adb đang thấy SHALL điền serial, và điền Name chỉ khi Name đang trống.

Dialog SHALL NOT ghi gì vào danh sách Device, `servers.json` hay `devices.json` cho tới khi bấm Add. Add SHALL kiểm tra và lưu Device, đóng dialog, báo "Added <tên>", và SHALL NOT mở tab hay kết nối. Dòng của Device mới trong dock Devices SHALL được làm nổi bằng màu nhấn trong khoảng 1,5 giây rồi trở lại như các dòng khác, nó SHALL hiện trong dock (bộ lọc đang che nó SHALL được xoá), và việc làm nổi SHALL NOT mở tab của Device. Nếu không lưu được, dialog SHALL ở lại và ghi lý do (ví dụ "Enter an address", "Enter a user", "A Device is already called …") ở một dòng ngay trên chân, cạnh nút Add; sửa bất kỳ trường nào SHALL xoá dòng đó. Nút Add SHALL luôn bấm được.

Chân SHALL có thêm nút phụ "Add and Connect" (giữa Cancel và Add; Add vẫn là nút chính). Add and Connect SHALL lưu đúng như Add (cùng kiểm tra, cùng dòng lỗi, cùng việc làm nổi dòng và xoá bộ lọc), rồi kết nối như khi bấm đúp dòng của Device: mở tab của Device và kết nối (SSH: Shell; ADB: Logcat; Browser: các tab của nó). Lưu không được thì dialog ở lại và không kết nối gì; lưu được mà kết nối hỏng thì Device vẫn được lưu và lỗi hiện trong tab của nó. Phím tắt của nó là ⌘ hoặc Ctrl + Shift + Enter.

Esc và Cancel SHALL đóng dialog và bỏ mọi thứ đã nhập. Bấm vào lớp phủ SHALL đóng dialog chỉ khi form còn nguyên như lúc mở; đã sửa gì thì bấm lớp phủ không làm gì. Enter trong ô một dòng và ⌘ hoặc Ctrl + Enter SHALL là Add; trong ô Variables Enter xuống dòng. Con trỏ ban đầu SHALL ở ô Name, nằm trên một hàng riêng ngay dưới "Connect with" và trên các trường địa chỉ; Name để trống khi bấm Add SHALL lấy tên mặc định của Device (SSH và Telnet: Host; Browser: `browser-<port>`; ADB: serial hoặc địa chỉ), thêm số nếu đã có; Name đã gõ SHALL NOT bị thay. Settings của Device đã lưu vẫn từ chối Name bị xoá trống. Mở Add Device khi dialog đang mở SHALL giữ dialog như đang có, không đặt lại form. Mở dialog SHALL đóng Open picker và Command Palette nếu đang mở.

Lệnh `devices.add` kèm `name` (agent hoặc script) SHALL vẫn lưu ngay không qua dialog. Dòng mô tả dưới Add Device ở trang mở đầu và ở menu ▾ SHALL ghi "SSH, ADB or Browser".

Lỗi lưu của Device Settings trong tab Device SHALL hiện cùng một dòng đó, cạnh nút Save, thay cho thông báo thoáng qua.

#### Scenario: Bấm Add Device
- **WHEN** chưa có trang Settings nào mở và người dùng bấm Add Device ở dock trái
- **THEN** dialog "Add Device" hiện với SSH được chọn, Name trống và con trỏ ở Name; danh sách Device và các file cấu hình chưa đổi

#### Scenario: Add thành công
- **WHEN** người dùng điền Name "lab-1", Host "10.0.0.5", User "pi" rồi bấm Add
- **THEN** dialog đóng, dock có dòng "lab-1" được làm nổi bằng màu nhấn, status báo "Added lab-1", không có tab nào mở và "lab-1" chưa kết nối

#### Scenario: Add and Connect
- **WHEN** người dùng điền Name "lab-4", Host "10.0.0.9", User "pi" rồi bấm Add and Connect (hoặc ⌘ Shift Enter)
- **THEN** dialog đóng, "lab-4" được lưu như khi bấm Add, tab của "lab-4" mở với Shell và Device kết nối

#### Scenario: Add and Connect không lưu được
- **WHEN** form chưa hợp lệ và người dùng bấm Add and Connect
- **THEN** dialog ở lại với dòng lý do trên chân, không có Device nào được lưu và không có tab nào mở

#### Scenario: Dòng mới hết nổi
- **WHEN** "lab-1" vừa được Add và đã qua 1,5 giây
- **THEN** dòng "lab-1" trong dock giống các dòng khác, và vẫn không có tab nào mở

#### Scenario: Bộ lọc che dòng mới
- **WHEN** ô lọc của dock đang là "prod" và người dùng Add "lab-1" (không khớp "prod")
- **THEN** ô lọc được xoá và dòng "lab-1" hiện, nổi bằng màu nhấn

#### Scenario: Thiếu địa chỉ
- **WHEN** người dùng điền Name "lab-1" và User "pi", để Host trống rồi bấm Add
- **THEN** dialog ở lại, dòng trên chân ghi "Enter an address", và không có Device nào được lưu

#### Scenario: Tên đã có
- **WHEN** "lab-1" đã có và người dùng Add một Device khác cũng tên "lab-1"
- **THEN** dialog ở lại và dòng trên chân ghi "A Device is already called lab-1"

#### Scenario: Chọn ADB
- **WHEN** người dùng chọn ADB trong dialog và adb thấy "Pixel 7" (serial R58N)
- **THEN** các mục Address, Sign in, Route của SSH ẩn đi; danh sách máy adb đứng đầu, ngay dưới Name, rồi "Enter by hand" (serial USB hoặc địa chỉ và cổng Wi-Fi, không cả hai) và "Pair with code…" hiện; bấm "Pixel 7" điền serial R58N, đánh dấu dòng đó và Name "Pixel 7" khi Name đang trống

#### Scenario: Name để trống
- **WHEN** người dùng để Name trống, điền Host "bench-host", User "pi" rồi bấm Add (hoặc Add and Connect)
- **THEN** Device được lưu với tên "bench-host" (ô Name hiện sẵn tên này mờ trong lúc đang trống), nếu tên đó đã có thì "bench-host 2"; Browser lấy `browser-<port>`, ADB lấy serial (hoặc địa chỉ Wi-Fi); Add and Connect mở tab của đúng tên đã lưu; form chưa có gì để đặt tên (Host trống) thì vẫn báo lỗi của trường thiếu ("Enter an address"), không phải "A Device needs a name"

#### Scenario: Name đã gõ
- **WHEN** người dùng đã gõ Name "bench-phone" rồi bấm một dòng máy adb đang thấy
- **THEN** serial được điền và Name vẫn là "bench-phone"

#### Scenario: Mục lục các mục
- **WHEN** dialog Add Device mở với SSH được chọn
- **THEN** cột bên trái thân form liệt kê Connection, Sign in, Route, Default Logs, Variables, Tags, Agents với Connection được đánh dấu; bấm "Sign in" cuộn thân form tới mục Sign in và đánh dấu nó; cuộn thân form tới cuối thì Agents được đánh dấu; đổi sang Browser thì cột chỉ còn Connection, Browser, Tags, Agents; Settings của một Device SSH có cùng cột ở bên trái form

#### Scenario: Thêm Jump Server ngay trong Route
- **WHEN** người dùng mở menu Route của một Device SSH và chọn "Add new Jump Server…"
- **THEN** một panel "New Jump Server" (Host, Port 22, User, Name, Sign in, "Add and use", Cancel) hiện dưới Route và menu đóng; "Add and use" với Host trống nói "Enter an address" tại ô Host và không lưu gì; với Host và User hợp lệ, app lưu ngay một Device SSH (Name trống lấy host) rồi chọn nó làm Jump Server của form, panel đóng; Jump Server đó là một phần bản nháp của form, được giữ khi Add hoặc Save; Esc đóng panel trước khi đóng dialog

#### Scenario: Cancel
- **WHEN** người dùng đã gõ vài trường rồi bấm Cancel hoặc Esc
- **THEN** dialog đóng, không có Device nào được lưu, và mở Add Device lại thì form trống

#### Scenario: Bấm lớp phủ
- **WHEN** dialog vừa mở và người dùng bấm vào lớp phủ
- **THEN** dialog đóng
- **WHEN** người dùng đã gõ một ký tự vào Name rồi bấm vào lớp phủ
- **THEN** dialog vẫn mở với những gì đã gõ

#### Scenario: Enter và Cmd+Enter
- **WHEN** form hợp lệ và người dùng bấm Enter trong ô Host, hoặc ⌘ Enter trong ô Variables
- **THEN** Device được lưu như khi bấm Add; Enter trong ô Variables thì chỉ xuống dòng

#### Scenario: Agent kèm name
- **WHEN** một agent gọi `devices.add` với `name` "lab-2", `host` và `user`
- **THEN** "lab-2" được lưu ngay, không có dialog nào hiện

#### Scenario: Lỗi lưu trong Settings
- **WHEN** người dùng xoá hết Host của "nas" trong Settings rồi bấm Save
- **THEN** dòng "Enter an address" hiện cạnh nút Save, không chỉ là thông báo thoáng qua, và Device vẫn như cũ

## MODIFIED Requirements

### Requirement: Chọn Connection Type trong tab Device
Tab Device SHALL có mục "Connect with" với năm lựa chọn SSH, ADB, Serial, Telnet, Browser, và SHALL chỉ hiện các mục của kiểu đang chọn. Device mới SHALL mặc định là SSH; Device import từ `~/.ssh/config` SHALL là SSH. Đổi kiểu SHALL NOT tự theo dõi gì (luật L28), và Live Log Space đang đọc Device đó SHALL giữ các dòng đã có. Đổi kiểu SHALL đặt cổng về cổng thường dùng của kiểu mới (SSH 22, ADB 5555, Browser 9222, Telnet 23) khi cổng đang đứng đúng cổng thường dùng của kiểu cũ; cổng người dùng đã sửa và các trường dùng chung như Host SHALL được giữ nguyên. Luật này áp dụng cho cả form Device Settings trong tab lẫn dialog Add Device.

#### Scenario: Đổi sang ADB
- **WHEN** người dùng mở tab Device của "tv-box" và chọn ADB
- **THEN** các mục Address, Sign in, Route của SSH ẩn đi; mục Device (USB/Wi-Fi) và Logcat hiện ra; chưa có gì được kết nối

#### Scenario: Đổi sang Browser
- **WHEN** người dùng mở tab Device mới và chọn Browser
- **THEN** chỉ còn host, cổng (9222), đường dẫn trình duyệt và nút "Open a browser"

#### Scenario: Cổng theo kiểu mới
- **WHEN** người dùng đang ở SSH với cổng 22 chưa sửa, chọn ADB và mở "Enter by hand" › Wi-Fi
- **THEN** ô Port là 5555 (qua USB không có ô Port)

#### Scenario: Cổng đã sửa được giữ
- **WHEN** người dùng đã đổi cổng SSH thành 2222 rồi chọn ADB và mở "Enter by hand" › Wi-Fi
- **THEN** ô Port vẫn là 2222

### Requirement: Menu chuột phải của dòng Device
Chuột phải lên một Device trong dock Devices SHALL mở menu gồm đúng ba mục, theo thứ tự: "Duplicate", "Copy address" và "Delete Device…". Menu SHALL NOT có mục kết nối, ngắt kết nối hay mở Settings. Chuột phải SHALL NOT mở tab của Device và SHALL NOT kết nối.

"Duplicate" SHALL mở dialog Add Device điền sẵn từ Device gốc: cùng Connection Type, địa chỉ, user, cách đăng nhập, tags và các cài đặt khác, với tên là tên gốc thêm " copy" (thêm số khi tên đó đã có). Device mới SHALL chỉ được lưu khi bấm Add, và SHALL NOT kết nối hay mở tab. Mật khẩu và passphrase đã lưu của Device gốc SHALL NOT được chép sang Device mới; "Agents may use this Device" SHALL NOT được chép.

"Copy address" SHALL chép địa chỉ đầy đủ của Device vào clipboard và báo đã chép.

"Delete Device…" SHALL hỏi lại ngay trên dòng Device, bằng cùng câu hỏi với mục Remove của Device Settings, với nút Delete và Cancel. Delete SHALL xoá Device với cùng kết quả như xoá từ Device Settings: tab của Device đóng nếu đang mở, và Log Space đang đọc Device giữ các dòng đã có. Cancel hoặc Esc SHALL để Device nguyên như cũ.

#### Scenario: Mở menu
- **WHEN** người dùng chuột phải "prod-2" trong dock Devices
- **THEN** menu có "Duplicate", "Copy address" và "Delete Device…", không có Connect, Disconnect hay Settings, và tab "prod-2" không mở

#### Scenario: Duplicate
- **WHEN** người dùng chọn "Duplicate" trên "prod-2" (SSH, `deploy@10.20.4.12:22`, tag "prod")
- **THEN** dialog Add Device hiện với Name "prod-2 copy", cùng địa chỉ, user và tag; chưa có Device mới nào trong dock cho tới khi bấm Add

#### Scenario: Duplicate rồi Add
- **WHEN** người dùng bấm Add trong dialog vừa hiện từ "Duplicate" trên "prod-2"
- **THEN** dock có thêm "prod-2 copy", không có tab nào mở và nó chưa kết nối

#### Scenario: Duplicate rồi Cancel
- **WHEN** người dùng bấm Cancel trong dialog vừa hiện từ "Duplicate"
- **THEN** dock không có Device mới

#### Scenario: Duplicate lần hai
- **WHEN** "prod-2 copy" đã có và người dùng chọn "Duplicate" trên "prod-2" lần nữa
- **THEN** dialog điền sẵn một tên khác với "prod-2 copy"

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
