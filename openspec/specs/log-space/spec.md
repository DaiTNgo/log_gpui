# log-space Specification

## Purpose
TBD - created by archiving change add-log-space. Update Purpose after archive.
## Requirements
### Requirement: Project chứa nhiều Log Space
Hệ thống SHALL cho mỗi Project chứa nhiều Log Space. Mỗi Log Space SHALL có một tên và một danh sách file. Hai Project SHALL NOT dùng chung Log Space.

#### Scenario: Nhiều Log Space trong một Project
- **WHEN** người dùng mở file thành Log Space "Payment" và "Auth" trong Project "Prod"
- **THEN** sidebar của Project "Prod" hiện cả hai Log Space

#### Scenario: Project khác không thấy
- **WHEN** người dùng chuyển sang Project "Staging"
- **THEN** sidebar không hiện "Payment" hay "Auth"

### Requirement: Log Space sinh ra từ lần mở file
Hệ thống SHALL NOT có dialog New Log Space hay cách nào tạo một Log Space rỗng để sau đó bỏ file vào. Mỗi lần mở SHALL tạo đúng một Log Space từ những gì được mở cùng lúc: Open Files (⌘O), thả file vào cửa sổ, Quick Connect, hoặc Follow từ một Device. Mở một file SHALL tạo Log Space một file; chọn nhiều file, một thư mục hay một glob trong cùng một lần SHALL tạo một Log Space chứa tất cả. Static hay Live, Log Space đích (mới hay đã có) và tên SHALL được chọn ngay trong lần mở đó ("As they are" hay "Follow as they grow"), mặc định Static cho file local và Live cho file trên Device. Nút **+** trên thanh tab SHALL là Open Files.

#### Scenario: Mở một file
- **WHEN** người dùng mở `api.log` bằng ⌘O
- **THEN** Static Log Space "api.log" có một file được tạo và mở, không có dialog đặt tên

#### Scenario: Mở nhiều file một lần
- **WHEN** người dùng chọn `api.log` và `worker.log` trong cùng một lần ⌘O
- **THEN** một Static Log Space chứa cả hai file được tạo, các dòng của hai file nằm trên cùng một timeline

#### Scenario: Không tạo Log Space rỗng
- **WHEN** người dùng bấm **+** trên thanh tab
- **THEN** Open Files mở ra; không có ô tên hay nút Create nào

### Requirement: Tên gợi ý, tự tăng số, sửa được
Khi mở vào một Log Space mới, ô Name SHALL điền sẵn tên gợi ý: tên file nếu chỉ có một file; tên thư mục, glob hoặc Device nếu các file đến từ đó; nếu không thì tên file đầu tiên. Mỗi file được thêm, vào Log Space mới hay Log Space đã có, SHALL có một tên trong Log Space đó, điền sẵn bằng tên file. Tên gợi ý đã có SHALL được thêm số trước phần mở rộng (`app.log` → `app 2.log`, `payments` → `payments 2`), kèm một dòng nhỏ nói tên gốc đã có. Người dùng SHALL sửa được mọi tên trước khi bấm Open hay Follow. Tên rỗng, hoặc tên đã có (Log Space khác trong Project, file khác trong Log Space đó hay file khác trong cùng lần mở), SHALL tô đỏ và làm mờ nút Open/Follow. Tên SHALL chỉ là tên hiển thị trên sidebar và tab; đường dẫn thật SHALL nằm ở tooltip. Người dùng SHALL đổi được tên sau đó qua menu chuột phải.

#### Scenario: Log Space trùng tên được thêm số
- **WHEN** Project đã có Log Space "payments" và người dùng mở hai file trong `logs.zip › payments/` vào một Log Space mới
- **THEN** ô Name điền sẵn "payments 2" kèm ghi chú "payments is taken"

#### Scenario: File trùng tên trong Log Space đã có
- **WHEN** "api-prod" đã có `app.log`, `app 2.log`, `app 3.log` và người dùng Follow `app.log` của prod-2 vào "api-prod"
- **THEN** tên điền sẵn cho file đó là "app 4.log"

#### Scenario: Cùng tên trong một lần mở
- **WHEN** người dùng Follow `app.log` trên prod-2 và prod-1 vào một Log Space mới
- **THEN** hai tên điền sẵn là "app.log" và "app 2.log"

#### Scenario: Người dùng sửa tên
- **WHEN** người dùng sửa "app 2.log" thành "app-prod1.log" rồi bấm Follow
- **THEN** sidebar hiện "app-prod1.log", tooltip vẫn là `prod-1:/var/log/api/app.log`

#### Scenario: Sửa thành tên đã có
- **WHEN** người dùng sửa tên một file thành "access.log" trong khi Log Space đã có `access.log`
- **THEN** ô đó tô đỏ ghi "taken" và nút Follow mờ đi cho tới khi tên khác đi

### Requirement: Nhận file khi mở
Thư mục được mở SHALL được mở rộng một cấp và chỉ lấy file text. File binary SHALL NOT được thêm và SHALL được báo trong Open Files kèm cảnh báo "Not a text file". Archive SHALL được giải nén ra cạnh nó theo spec `archive-unpack`, và các Unpacked File của nó SHALL được mở như file local. Archive SHALL chỉ mở được thành Static Log Space; mở Archive khi đang chọn Live SHALL báo "Archives can only be opened as Static". Static Log Space mở từ đúng một Archive SHALL được đặt tên theo Archive, bỏ đuôi nén (`foo.zip` thành "foo", `logs.tar.gz` thành "logs").

#### Scenario: Mở thư mục
- **WHEN** người dùng mở thư mục `logs/` chứa `a.log`, `b.log` và thư mục con `old/`
- **THEN** một Log Space "logs" có `a.log` và `b.log` được tạo, không có file nào trong `old/`

#### Scenario: Mở Archive
- **WHEN** người dùng mở `~/Downloads/bundle.zip` chứa `var/log/app.log`
- **THEN** `~/Downloads/bundle/var/log/app.log` có trên đĩa, và Static Log Space "bundle" chứa file đó được tạo

#### Scenario: File binary
- **WHEN** người dùng chọn `api.log` cùng `core.dump` có byte NUL
- **THEN** Open Files báo `core.dump` "Not a text file" và chỉ mở `api.log`

### Requirement: Xóa Log Space
Hệ thống SHALL xóa Log Space bằng "Remove Log Space" trong menu chuột phải của nó trên sidebar hoặc trong Command Palette, mà SHALL NOT hỏi xác nhận. Status bar SHALL hiện ngay "Removed the Log Space <tên> — the files stay where they are" kèm "Undo ⌘Z", và ⌘Z SHALL đưa Log Space về như trước, cùng các tab, File View và Bookmark của nó. Xóa Log Space SHALL đóng mọi tab và File View của nó. Xóa Log Space SHALL NOT đụng tới file trên đĩa hay trên server. Nút ✕ của tab SHALL NOT xóa Log Space.

#### Scenario: Xóa Static
- **WHEN** người dùng chọn "Remove Log Space" trên Static Log Space "Payment"
- **THEN** "Payment" và các tab của nó biến mất mà không có hộp thoại nào, status bar hiện thông báo có Undo, và file log trên đĩa vẫn còn

#### Scenario: Undo
- **WHEN** người dùng Remove "Payment" đang có tab "Payment" và File View `api.log`, rồi nhấn ⌘Z
- **THEN** "Payment" quay lại sidebar đúng chỗ cũ, với tab "Payment", File View `api.log` và các Bookmark của nó

### Requirement: Thứ tự file trong Log Space
Hệ thống SHALL sắp file trong mỗi Log Space theo thứ tự thêm vào (mặc định) hoặc theo tên, chọn qua "Sort files by" trong menu chuột phải. Người dùng SHALL kéo thả được một file trong danh sách file của Log Space tới chỗ khác. Khi đó "Sort files by" SHALL thành "Custom". Một Rotation Chain SHALL được kéo như một khối, và các file trong chain SHALL NOT kéo riêng được, vì thứ tự trong chain theo chiều đánh số của nó. Thứ tự này SHALL được dùng cho sidebar, cho Row Order File và Auto, khi hai dòng trùng timestamp, và cho thứ tự liệt kê file ở mọi nơi khác. Thứ tự Custom SHALL được lưu cùng Log Space.

#### Scenario: Đổi sang theo tên
- **WHEN** Log Space thêm `worker.log` trước rồi `api.log`, và người dùng chọn "Sort files by → Name"
- **THEN** sidebar liệt kê `api.log` trước `worker.log`

#### Scenario: Kéo thả
- **WHEN** Log Space có `api.log`, `worker.log`, Row Order là File, và người dùng kéo `worker.log` lên trên `api.log`
- **THEN** các row của `worker.log` đứng trước các row của `api.log`, và "Sort files by" hiện "Custom"

#### Scenario: Kéo một Rotation Chain
- **WHEN** Log Space có chain `app.log.1`, `app.log` và file `worker.log`, và người dùng kéo `app.log` xuống dưới `worker.log`
- **THEN** cả `app.log.1` và `app.log` cùng xuống dưới `worker.log`, theo thứ tự cũ trong chain

### Requirement: Sidebar Log Space phẳng
Sidebar SHALL liệt kê Log Space thành một danh sách phẳng, không có thư mục hay nhóm Log Space. Mỗi dòng SHALL chỉ hiện biểu tượng và tên của Log Space hoặc file: SHALL NOT hiện số dòng, trạng thái (kết nối, retry, gone, mới) hay nơi file nằm. Đường dẫn đầy đủ, Device và trạng thái SHALL nằm ở tooltip. Log Space một file SHALL là một dòng không có chevron. Log Space nhiều file SHALL có chevron; mở ra SHALL hiện file của nó đúng một cấp bên dưới, SHALL NOT có cấp Device hay cấp glob. Chỉ bấm chevron SHALL thu gọn hoặc mở rộng danh sách file. Bấm vào phần còn lại của dòng Log Space SHALL mở Log Space với mọi file gộp theo thời gian, và SHALL NOT thu gọn hay mở rộng. Bấm một file SHALL mở File View của riêng file đó. Log Space không có tab nào đang mở SHALL hiện tên mờ hơn. Bấm Log Space đã có tab SHALL kích hoạt tab đó. Log Space SHALL được xếp theo lúc tạo, mới nhất ở dưới, và người dùng SHALL kéo thả được để đổi thứ tự; thứ tự đó SHALL được giữ qua lần khởi động.

#### Scenario: Bấm dòng thì mở, bấm chevron thì gập
- **WHEN** "api-prod" đang mở rộng và người dùng bấm vào tên "api-prod"
- **THEN** tab "api-prod" mở với các dòng của mọi file gộp theo thời gian, và danh sách file vẫn mở rộng; chỉ khi bấm chevron thì danh sách mới thu gọn

#### Scenario: Log Space chưa mở
- **WHEN** "Payment" có tab đang mở và "Auth" không có tab nào
- **THEN** "Auth" hiện tên mờ hơn "Payment", và bấm "Auth" mở tab "Auth"

#### Scenario: Kéo thả
- **WHEN** sidebar có "Payment" rồi "Auth", người dùng kéo "Auth" lên trên "Payment", rồi khởi động lại app
- **THEN** sidebar có "Auth" trước "Payment"

#### Scenario: Một file thì không có chevron
- **WHEN** Project có Log Space "db.log.1.gz" chỉ có một file
- **THEN** sidebar hiện một dòng chỉ có "db.log.1.gz", không có chevron, không có số dòng hay thư mục

#### Scenario: Xem từng file của Log Space nhiều file
- **WHEN** người dùng bấm chevron của "api-prod" rồi bấm `app.log` có tooltip `prod-2:/var/log/api/app.log`
- **THEN** các file của "api-prod" hiện ngay một cấp bên dưới, và File View của `prod-2:/var/log/api/app.log` mở trong tab riêng

### Requirement: Tab theo view
Hệ thống SHALL mở mỗi Log Space và mỗi File View trong một tab riêng. Mở một Log Space hoặc File View đã có tab SHALL kích hoạt tab đó thay vì mở tab mới. Đóng tab bằng ✕, ⌘W hoặc "Close Tab" SHALL chỉ đóng tab, và Log Space SHALL vẫn còn.

#### Scenario: Mở lại
- **WHEN** tab "Payment" đang mở và người dùng bấm "Payment" trên sidebar
- **THEN** tab "Payment" được kích hoạt và số tab không đổi

#### Scenario: Log Space và File View là hai tab
- **WHEN** tab "Payment" đang mở và người dùng bấm `api.log` của "Payment"
- **THEN** một tab mới cho File View `api.log` được mở

#### Scenario: Đóng File View
- **WHEN** tab "Payment" và File View `api.log` đang mở, và người dùng đóng File View `api.log`
- **THEN** tab "Payment" vẫn mở và `api.log` vẫn thuộc "Payment"

### Requirement: Đổi tên Log Space
Hệ thống SHALL cho đổi tên Log Space qua menu chuột phải. Tên mới, sau khi bỏ khoảng trắng hai đầu, SHALL NOT rỗng và SHALL NOT trùng tên Log Space khác trong cùng Project.

#### Scenario: Đổi sang tên trùng
- **WHEN** người dùng đổi "Auth" thành "Payment" trong khi "Payment" đã có
- **THEN** tên không đổi và hiện thông báo tên đã tồn tại

### Requirement: Thả file vào cửa sổ tạo Static Log Space
Thả file hoặc thư mục vào cửa sổ SHALL tạo ngay một Static Log Space chứa mọi file đã thả, theo cùng quy tắc nhận file như khi mở.
- Nếu đã có một Static Log Space chứa đúng các file đó (không thêm, không thiếu, không kể thứ tự), hệ thống SHALL mở Log Space đó thay vì tạo mới, và status bar SHALL hiện "Opened the existing Log Space <tên>" kèm "Make a new one". Bấm "Make a new one" SHALL tạo Log Space mới như khi chưa có. Quy tắc này cũng SHALL áp dụng khi mở file bằng Open picker vào một Log Space mới, và khi mở file từ dòng lệnh.
- Tên SHALL là tên gợi ý, theo cùng quy tắc tự tăng số; người dùng đổi được sau qua menu chuột phải.
- Archive SHALL được giải nén xong rồi mới tạo Log Space. Trong lúc giải nén, status bar SHALL hiện tiến độ theo spec `archive-unpack`.
- Nếu không có file nào, hoặc có ít nhất một file không thêm được (không phải text, quá lớn, không đọc được, Archive không có file text), hệ thống SHALL NOT tạo Log Space. Thay vào đó, hệ thống SHALL mở Open Files với danh sách đã thả và lỗi của từng file.
- Khi đang có dialog khác mở, thả file SHALL bị bỏ qua.

#### Scenario: Thả một file
- **WHEN** không có dialog nào mở và người dùng thả `api.log` vào cửa sổ
- **THEN** Static Log Space "api.log" chứa `api.log` được tạo, được mở, và không có dialog nào hiện ra

#### Scenario: Thả nhiều file
- **WHEN** người dùng thả `api.log` cùng `worker.log`
- **THEN** một Static Log Space "api.log" chứa cả hai file được tạo ("api.log 2" nếu đã có), có chevron trên sidebar

#### Scenario: Thả lại đúng các file đã có
- **WHEN** Static Log Space "payments" chứa `api.log` và `worker.log`, và người dùng thả `worker.log` cùng `api.log`
- **THEN** "payments" được mở, không có Log Space mới, và status bar hiện "Opened the existing Log Space payments" kèm "Make a new one"

#### Scenario: Thả Archive
- **WHEN** người dùng thả `logs.tar.gz` chứa `a.log` và `b.log`
- **THEN** status bar hiện tiến độ giải nén, rồi `logs/a.log` và `logs/b.log` có trên đĩa cạnh `logs.tar.gz`, và một Static Log Space "logs" chứa hai file đó được tạo

#### Scenario: Có file không dùng được
- **WHEN** người dùng thả `api.log` cùng `core.dump` có byte NUL
- **THEN** không Log Space nào được tạo, và Open Files mở với `api.log` và `core.dump` kèm cảnh báo "Not a text file"

### Requirement: Loại file theo loại Log Space
Hệ thống SHALL quy định loại file theo loại Log Space:
- Static Log Space SHALL chỉ chứa file có sẵn trên đĩa (Unpacked File cũng là file local) và Remote Copy.
- Live Log Space SHALL chỉ chứa file local có sẵn trên đĩa, Remote File, Live Glob và Remote Command; nó SHALL NOT chứa Remote Copy.
- Mở một Archive SHALL chỉ thêm Unpacked File của nó vào Static Log Space. Một Unpacked File người dùng tự chọn như file local SHALL được nhận vào Live Log Space như mọi file local.

#### Scenario: Menu của Static
- **WHEN** người dùng chuột phải lên một Static Log Space
- **THEN** menu có "Add files…" và không có "Follow other files…"

#### Scenario: Menu của Live
- **WHEN** người dùng chuột phải lên một Live Log Space
- **THEN** menu có "Follow other files…" và không có "Add files…"

#### Scenario: Open in full tạo Remote Copy trong Static
- **WHEN** người dùng chọn "Open in full" trên Remote File `web1:/app/app.log` của một Live Log Space
- **THEN** Remote Copy `web1:/app/app.log` được thêm vào một Static Log Space, không vào Live Log Space đó

### Requirement: File trên đĩa chỉ đọc
Hệ thống SHALL NOT sửa, đổi tên hay xóa file local của Static Log Space hay Live Log Space trên đĩa, kể cả Unpacked File. Gỡ file khỏi Log Space, hay Remove Log Space, SHALL chỉ bỏ nó khỏi danh sách. Archive SHALL NOT bị sửa; việc ghi duy nhất hệ thống làm khi mở Archive là tạo Unpacked File mới cạnh nó, theo spec `archive-unpack`.

#### Scenario: Gỡ file
- **WHEN** người dùng chọn "Remove from Log Space" trên `api.log`
- **THEN** `api.log` biến mất khỏi Log Space, file trên đĩa vẫn còn nguyên, và các Marker của nó bị bỏ

#### Scenario: Remove Log Space từ Archive
- **WHEN** người dùng Remove Static Log Space "bundle" mở từ `bundle.zip`, và thông báo Undo đóng
- **THEN** folder `bundle/` cạnh `bundle.zip` và mọi file trong đó vẫn còn nguyên

#### Scenario: Gỡ file cuối cùng
- **WHEN** người dùng gỡ file duy nhất của một Static Log Space
- **THEN** hệ thống hỏi trước, rồi xoá luôn Log Space đó vì không có Log Space rỗng; file trên đĩa vẫn còn

### Requirement: Thêm file vào Log Space đã có
Hệ thống SHALL cho thêm file local vào Static Log Space và Live Log Space qua "Add files…", nhận file theo cùng quy tắc như khi mở. Log Space một file được thêm file SHALL thành Log Space nhiều file có chevron; gỡ về còn một file SHALL trở lại một dòng. File đã có trong Log Space SHALL bị bỏ qua kèm thông báo nhẹ.

#### Scenario: Thêm file trùng
- **WHEN** Log Space đã có `/var/log/api.log` và người dùng thêm lại file đó
- **THEN** danh sách file không đổi và hiện thông báo file đã có

#### Scenario: Thêm file vào Live
- **WHEN** người dùng chọn "Add files…" trên một Live Log Space và chọn `worker.log`
- **THEN** `worker.log` được thêm vào và được theo dõi khi có dòng mới

### Requirement: Session cũ mở được với loại mới
Hệ thống SHALL mở session đã lưu với loại cũ: Imported Log Space SHALL mở thành Static Log Space, Remote Log Space SHALL mở thành Live Log Space, với nguyên file, Filter, Marker và tab. Lần lưu sau SHALL ghi tên loại mới. Khi session có Imported Log Space chứa file local, hệ thống SHALL hiện một lần notice "Imported Log Spaces are now Static. Create a Live Log Space to follow files."

#### Scenario: Mở session có Imported
- **WHEN** session đã lưu có Imported Log Space "Payment" chứa `api.log` với một Marker
- **THEN** "Payment" mở thành Static Log Space, vẫn có `api.log` và Marker đó, và notice hiện một lần

#### Scenario: Mở session có Remote
- **WHEN** session đã lưu có Remote Log Space "Checkout" với `web1:/app/app.log`
- **THEN** "Checkout" mở thành Live Log Space và `web1:/app/app.log` được đọc live như trước

### Requirement: Hành động theo loại file
Thanh trên của tab log SHALL có, ở góc phải, nút Pause/Resume và Clear (chỉ khi thứ đang xem có file live). Menu ⋯ của dock Log Spaces và menu chuột phải trên sidebar của cùng Log Space hay file SHALL có cùng các mục, cùng thứ tự, chia ba nhóm cách nhau bằng dấu ngăn:
1. Nguồn: Add files…; Follow other files…, Reconnect, Open Device.
2. File: Download, "Save output as .log…", "Download remote files…", Open in new Log Space, Reveal in Finder, Copy path hoặc "Copy command", submenu "Log Format".
3. Rename…, Remove.

Menu SHALL NOT có Pause/Resume, Clear hay Load more: các việc đó chỉ ở thanh trên, trong view và Command Palette. Dòng trên sidebar SHALL NOT có icon hành động. Mục nào không áp dụng SHALL bị bỏ hẳn, SHALL NOT hiện mờ; nhóm không còn mục nào SHALL NOT để lại dấu ngăn:
- Remote File và file do Live Glob tìm thấy: Download (Open in full thành Remote Copy), Open in new Log Space, Copy path.
- Remote Command: "Save output as .log…", Open in new Log Space, "Copy command".
- File local, kể cả Unpacked File: Open in new Log Space, Reveal in Finder, Copy path, submenu "Log Format". Với Unpacked File, Reveal in Finder SHALL chọn chính Unpacked File (không phải Archive) và Copy path SHALL chép đường dẫn của nó.
- File đã mất (gone): chỉ Copy path, Rename và Remove from Log Space.
- Dòng của một Static Log Space: "Add files…", Rename, "Remove Log Space…".
- Dòng của một Live Log Space: "Follow other files…"; Reconnect chỉ khi có file của nó đang mất kết nối; Open Device chỉ khi nó đọc từ một Device còn trong danh sách Device; "Download remote files…" khi có từ hai file và có Remote File; Rename, "Remove Log Space…".
- Log Space nhiều file SHALL NOT có Open in new Log Space trên dòng của Log Space.

Log Space một file SHALL có các mục của dòng Log Space cùng các mục của file đó, trừ Open in new Log Space. Mọi mục SHALL tác động lên Log Space hay file của dòng được bấm, kể cả khi nó không phải tab đang mở. Clear SHALL chỉ bỏ dòng đã nhận khỏi view, SHALL NOT đụng tới file thật.

#### Scenario: Remote File trong Log Space nhiều file
- **WHEN** người dùng chuột phải lên `app 2.log` (prod-2) của "api-prod"
- **THEN** menu có Download, Open in new Log Space, Copy path, Rename… và Remove from Log Space, theo thứ tự đó, giống hệt menu ⋯ khi dòng `app 2.log` đang được chọn

#### Scenario: Menu không lặp nút của thanh trên
- **WHEN** người dùng chuột phải lên Live Log Space "api-prod" đang có Remote File
- **THEN** menu không có Pause, Resume, Clear hay Load more, và thanh trên của tab "api-prod" vẫn có Pause và Clear

#### Scenario: File local Static
- **WHEN** người dùng mở `db.log.1.gz` và mở menu ⋯
- **THEN** thanh trên không có Pause hay Clear, và menu có Add files…, Reveal in Finder, Copy path, Log Format (submenu), Rename… và Remove Log Space…, theo thứ tự đó

#### Scenario: Menu của Unpacked File
- **WHEN** người dùng chuột phải lên `app.log` trong Static Log Space "bundle" có hai file, mở từ `~/Downloads/bundle.zip`
- **THEN** menu có Open in new Log Space, Reveal in Finder, Copy path, Log Format (submenu), Rename… và Remove from Log Space, không có "Extract this file…"; Reveal in Finder chọn `~/Downloads/bundle/var/log/app.log`, và Copy path chép đúng đường dẫn đó

#### Scenario: Add files vào Static Log Space
- **WHEN** người dùng chuột phải lên Static Log Space "Checkout" và chọn "Add files…"
- **THEN** Open Files mở với đích đã chọn sẵn là "Checkout", và file được chọn ở đó thêm vào "Checkout"

#### Scenario: Dòng file không có Add files
- **WHEN** người dùng chuột phải lên `a.log` trong Static Log Space "Checkout" có hai file
- **THEN** menu không có "Add files…"

#### Scenario: Reconnect khi mất kết nối
- **WHEN** kết nối tới `prod-2` bị mất, và người dùng chuột phải lên "api-prod" rồi chọn Reconnect
- **THEN** mọi file đang mất kết nối của "api-prod" thử kết nối lại ngay, không chờ hết thời gian đếm ngược

#### Scenario: Không có Reconnect khi đang kết nối
- **WHEN** mọi file của "api-prod" đang nhận dòng bình thường, và người dùng chuột phải lên "api-prod"
- **THEN** menu không có Reconnect

#### Scenario: Reconnect trên Log Space không mở
- **WHEN** tab đang mở là "Checkout", "api-prod" đang mất kết nối, và người dùng chuột phải lên "api-prod" rồi chọn Reconnect
- **THEN** "api-prod" thử kết nối lại, và "Checkout" không đổi

#### Scenario: Open Device
- **WHEN** người dùng chuột phải lên "api-prod" (đọc từ `prod-2`) và chọn Open Device
- **THEN** tab của Device `prod-2` mở ra

#### Scenario: Live Log Space local không có Open Device
- **WHEN** người dùng chuột phải lên một Live Log Space chỉ chứa `api.log` và `worker.log` trên máy này
- **THEN** menu không có Open Device và không có Reconnect

#### Scenario: Clear không đụng file
- **WHEN** người dùng bấm Clear ở thanh trên khi đang xem `app 2.log`
- **THEN** các dòng đã nhận biến khỏi view, và file `/var/log/api/app.log` trên prod-2 không đổi

### Requirement: Màn mở đầu khi chưa có gì
Khi Project chưa có Log Space nào, chưa có Device nào và không có tab nào mở, vùng giữa cửa sổ SHALL là một trang mở đầu, không có thanh tab hay status bar của log, và không có dock phải. Trang SHALL theo kiểu trang chào của một editor: không có khung hay hộp, chỉ các mục, mỗi mục một tiêu đề chữ hoa kèm đường kẻ mảnh và các dòng phẳng (icon, tên, phím ở mép phải; hover tô nền). Trang SHALL chỉ gồm:
- tiêu đề "Open a log to begin" kèm icon và một câu nói mỗi lần mở thành một Log Space bên trái;
- mục "Open" với dòng "Open Files…" (⌘O) và "Open Folder…", dưới đó một dòng chữ nói rằng thả file hay thư mục vào đâu trong cửa sổ cũng được, và ghi chú file được đọc tại chỗ, không bị đổi;
- mục "On a server" với Quick Connect… (⌘⇧O), "Import N hosts from ~/.ssh/config" khi tìm thấy host chưa lưu, và "Add Device…";
- mục "More" với Command Palette (⌘K) và Settings (⌘,).
Trang SHALL NOT có Recent, mẹo hay tour. Dock Log Spaces SHALL ghi "No Log Spaces yet" kèm Open Files…. Khi có Log Space đầu tiên, trang SHALL được thay bằng tab của Log Space đó. Đóng tab cuối cùng khi đã có Log Space SHALL NOT quay về trang này, mà để trống vùng giữa.

#### Scenario: Lần đầu mở app
- **WHEN** người dùng mở app lần đầu, chưa có Log Space hay Device nào
- **THEN** không có tab nào, vùng giữa là trang mở đầu với vùng thả, Open Files… và mục On a server, và dock Log Spaces ghi "No Log Spaces yet"

#### Scenario: Thả file vào trang mở đầu
- **WHEN** người dùng thả `api.log` vào trang mở đầu
- **THEN** Log Space "api.log" được tạo, hiện trong dock Log Spaces, và mở trong tab đầu tiên thay cho trang mở đầu

