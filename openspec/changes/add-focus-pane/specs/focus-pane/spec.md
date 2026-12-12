## ADDED Requirements

### Requirement: Bố cục Bottom View
Hệ thống SHALL hiện Bottom View bên dưới view, rộng bằng view, nằm giữa dock trái và dock phải; hai dock chạy hết chiều cao cửa sổ như trong Zed. Người dùng SHALL kéo được ranh giới giữa view và Bottom View để đổi chiều cao. Hệ thống SHALL có nút trên thanh Search và một phím tắt để bật/tắt Bottom View. Trạng thái mở và chiều cao SHALL được nhớ theo ứng dụng, không theo tab.

#### Scenario: Pane nằm giữa hai dock
- **WHEN** Bottom View đang mở và cả hai dock đang hiện
- **THEN** Bottom View trải từ mép phải dock trái tới mép trái dock phải, và hai dock chạy tiếp xuống tới đáy cửa sổ

#### Scenario: Bật tắt
- **WHEN** người dùng bấm nút Bottom View trên thanh Search
- **THEN** Bottom View ẩn đi và view chiếm lại toàn bộ chiều cao

#### Scenario: Nhớ chiều cao
- **WHEN** người dùng kéo Bottom View cao 300px, chuyển sang tab Log Space khác rồi khởi động lại ứng dụng
- **THEN** Bottom View vẫn mở và cao 300px

### Requirement: Nội dung Focus Tab
Focus Tab đang mở SHALL liệt kê đúng các dòng qua Filter của view và qua Search Expression của tab, theo thứ tự của view. Search Expression rỗng SHALL không giới hạn theo Search; Filter rỗng SHALL không giới hạn theo Filter. Khi cả hai rỗng, Focus Tab SHALL không liệt kê dòng nào và SHALL hiện gợi ý gõ Search hoặc chọn Filter.

#### Scenario: Filter và Search cùng áp dụng
- **WHEN** Filter chỉ hiện `level` = `ERROR` và Search Expression là `timeout`
- **THEN** Focus Tab liệt kê các dòng `ERROR` có chứa `timeout`, và view vẫn hiện mọi dòng

#### Scenario: Chỉ có Filter
- **WHEN** Search Expression rỗng và Filter chỉ hiện `module` = `DB`
- **THEN** Focus Tab liệt kê mọi dòng có `module` = `DB`

#### Scenario: Cả hai rỗng
- **WHEN** Search Expression rỗng và không có Filter nào
- **THEN** Focus Tab trống và hiện gợi ý

#### Scenario: Continuation Line
- **WHEN** Search Expression là `NullPointerException` và chỉ một dòng stack trace (Continuation Line) chứa chữ đó
- **THEN** Focus Tab liệt kê đúng dòng stack trace đó, không kèm Parent Line

### Requirement: Cách hiện dòng trong Bottom View
Mỗi dòng trong Bottom View SHALL hiện raw line đúng như lưu trữ, với số dòng trong file ở Gutter. Khi view có nhiều Source File, mỗi dòng SHALL hiện tên Source File. Mọi lần xuất hiện của Phrase trong Search Expression SHALL được tô. Bottom View SHALL hiện Marker và Level Marker. Bottom View SHALL tô Highlight Rule như ở view.

#### Scenario: Log Space nhiều file
- **WHEN** Log Space có `api.log` và `worker.log` và Focus Tab liệt kê dòng 42 của `worker.log`
- **THEN** dòng đó hiện số `42` và tên `worker.log`

#### Scenario: File View
- **WHEN** view là File View `api.log`
- **THEN** các dòng trong Bottom View không hiện tên file

#### Scenario: Highlight Rule như ở view
- **WHEN** có Highlight Rule `module` = `DB` màu xanh và Focus Tab liệt kê một dòng `DB`
- **THEN** dòng đó trong Bottom View được tô màu xanh như ở view

### Requirement: Đồng bộ dòng hiện tại với view
Dòng hiện tại của Focus Tab và dòng đang chọn ở view SHALL luôn đi theo nhau. Bấm một dòng trong Bottom View SHALL cuộn view tới dòng đó và chọn nó. Nhảy tới Match ở view SHALL chọn dòng đó trong Bottom View và cuộn pane tới. Chọn ở view một dòng không có trong Focus Tab SHALL cuộn pane tới dòng gần nhất phía trước có trong tab, nhưng SHALL NOT chọn nó.

#### Scenario: Bấm trong pane
- **WHEN** người dùng bấm dòng 1200 trong Bottom View
- **THEN** view cuộn tới dòng 1200 và dòng đó được chọn

#### Scenario: Next ở view
- **WHEN** người dùng bấm next trên thanh Search
- **THEN** view nhảy tới Match kế tiếp và Bottom View chọn đúng dòng đó

#### Scenario: Chọn dòng không có trong tab
- **WHEN** Focus Tab có dòng 100 và 300, và người dùng bấm dòng 250 ở view
- **THEN** Bottom View cuộn tới dòng 100 và không dòng nào trong pane được chọn

### Requirement: Focus Tab đánh số
Bottom View SHALL có ít nhất một Focus Tab. Mỗi Focus Tab SHALL có Search Expression riêng. Nút "+" SHALL tạo một Focus Tab trống mang số lớn nhất hiện có cộng một, mở nó và đặt con trỏ vào ô Search. Số của các tab còn lại SHALL NOT đổi khi một tab bị đóng. Nhãn tab SHALL là số kèm phần đầu của Search Expression. Khi chỉ còn một tab, tab đó SHALL NOT có nút đóng.

#### Scenario: Thêm tab
- **WHEN** đang có tab 1 và 3 và người dùng bấm "+"
- **THEN** tab 4 được tạo, được mở, và ô Search trống

#### Scenario: Đóng tab giữa
- **WHEN** có tab 1, 2, 3 và người dùng đóng tab 2
- **THEN** còn tab 1 và 3 với số không đổi

#### Scenario: Tab cuối
- **WHEN** chỉ còn tab 1
- **THEN** tab 1 không có nút đóng

### Requirement: Ô Search sửa tab đang mở
Ô Search trên toolbar SHALL luôn hiện và sửa Search Expression của Focus Tab đang mở. View SHALL chỉ tô Match của tab đang mở, và bộ đếm Match, next/prev, overview ruler SHALL theo tab đó. Mọi Focus Tab của một view SHALL dùng chung Filter của view đó.

#### Scenario: Đổi tab đổi ô Search
- **WHEN** tab 1 có `timeout`, tab 2 có `refused`, và người dùng mở tab 2
- **THEN** ô Search hiện `refused` và view chỉ tô Match của `refused`

#### Scenario: Filter dùng chung
- **WHEN** người dùng tích `ERROR` ở Filter khi đang mở tab 1, rồi mở tab 2
- **THEN** tab 2 cũng chỉ liệt kê dòng `ERROR`

### Requirement: Mở tab nhảy view tới dòng hiện tại của tab
Mỗi Focus Tab SHALL nhớ dòng hiện tại của nó; khi tab có kết quả Focus Find đang chọn thì đó là dòng hiện tại. Mở một Focus Tab SHALL cuộn view tới dòng hiện tại của tab đó và chọn nó, nếu dòng đó vẫn còn trong tab.

#### Scenario: Quay lại tab
- **WHEN** ở tab 1 người dùng dùng Focus Find tới dòng 500, chuyển sang tab 2, rồi mở lại tab 1
- **THEN** view cuộn tới dòng 500 và dòng đó được chọn

### Requirement: Focus Find
Mỗi Focus Tab SHALL có ô Focus Find riêng trong Bottom View. Focus Find SHALL dùng cùng cú pháp và luật khớp với Search Expression, và SHALL chỉ tìm trong các dòng tab đang liệt kê. Focus Find SHALL NOT thu hẹp tab. Kết quả Focus Find SHALL chỉ được tô trong Bottom View. Focus Find SHALL có next/prev quay vòng, và SHALL NOT hiện số đếm kết quả hay số dòng. Nhảy tới một kết quả SHALL đổi dòng hiện tại của tab, nên view cuộn theo.

#### Scenario: Không thu hẹp
- **WHEN** Focus Tab liệt kê 40 dòng và người dùng gõ `user=42` vào Focus Find, có 3 dòng khớp
- **THEN** tab vẫn liệt kê 40 dòng, 3 dòng khớp được tô trong pane, và không có số đếm nào hiện

#### Scenario: Không tô ở view
- **WHEN** Focus Find là `user=42`
- **THEN** view không tô `user=42`, chỉ tô Match của Search Expression

#### Scenario: Cú pháp chung
- **WHEN** người dùng gõ `user=42 || user=43` vào Focus Find
- **THEN** các dòng chứa `user=42` hoặc `user=43` là kết quả

### Requirement: Nhớ Focus Tab theo view
Hệ thống SHALL nhớ các Focus Tab của mỗi view (Log Space hoặc File View), gồm số, Search Expression, Focus Find, dòng hiện tại và tab đang mở, và SHALL khôi phục chúng khi mở lại view hoặc khởi động lại ứng dụng. View chưa có Focus Tab nào được nhớ SHALL mở với một tab 1 trống.

#### Scenario: Khôi phục
- **WHEN** Log Space "Payment" có tab 1 `timeout` và tab 3 `refused` đang mở, người dùng đóng tab "Payment" rồi mở lại
- **THEN** có tab 1 `timeout` và tab 3 `refused`, tab 3 đang mở và ô Search hiện `refused`

#### Scenario: Trạng thái cũ
- **WHEN** người dùng mở một Log Space được lưu trước khi có Bottom View
- **THEN** Bottom View có một tab 1 trống

### Requirement: Bottom View cập nhật theo nội dung
Hệ thống SHALL tính lại Focus Tab khi có dòng mới do tail, khi Filter đổi, và khi Search Expression hợp lệ đổi. Dòng hiện tại của tab SHALL được giữ nếu dòng đó vẫn còn trong tab.

#### Scenario: Tail
- **WHEN** Search Expression là `timeout` và file đang tail nhận thêm một dòng chứa `timeout`
- **THEN** dòng đó được thêm vào cuối Focus Tab mà dòng hiện tại không đổi

### Requirement: Chép từ Bottom View
Chép vùng chọn trong Bottom View SHALL chỉ cho text lưu trữ của các dòng pane đang liệt kê, theo thứ tự trong pane.

#### Scenario: Chép nhiều dòng
- **WHEN** Focus Tab liệt kê dòng 10, 50, 90 và người dùng chọn cả ba rồi bấm ⌘C
- **THEN** clipboard có đúng ba dòng 10, 50, 90, mỗi dòng một hàng

### Requirement: Hành động trên dòng của Focus Tab và Bookmarks
Đầu Bottom View SHALL có nút Copy và nút ⋯ cho tab đang mở. Dòng của Focus Tab hay Bookmarks là tập dòng, không phải file: ⋯ SHALL có "Export lines…" (lưu ra .log; với Bookmarks thêm .md và mục "Copy as Markdown") và "Open in new tab" (Log Space đó trong tab mới, với Search ấy làm Filter, hoặc chỉ các dòng đã Bookmark). Bottom View SHALL NOT có Clear, vì Clear trên Log Space đã làm trống nó, và SHALL NOT có "Open in new Log Space", vì Log Space chỉ sinh ra từ file hoặc server.

#### Scenario: Xuất kết quả Search
- **WHEN** Focus Tab "timeout && (payment || …)" đang có 38 dòng và người dùng chọn ⋯ › Export lines…
- **THEN** 38 dòng đó được lưu ra một file .log; muốn xem như log thì mở file đó như mọi file khác

#### Scenario: Mở Search trong tab mới
- **WHEN** người dùng chọn ⋯ › Open in new tab trên Focus Tab đó
- **THEN** một tab mới của "api-prod" mở với Search đó làm Filter, và tab cũ không đổi

### Requirement: Bốn phần của Bottom View và chỗ đặt
Cửa sổ của một tab log SHALL có Main View (view log và thanh trên của nó) ở trên và Bottom View ở dưới. Hàng tab của Bottom View SHALL chia nhóm theo thứ tự, có vạch ngăn giữa các nhóm: các Focus Tab, các tab Bookmarks, Terminal, Inspector. Inspector, và Terminal ở Live Log Space, SHALL có đúng một tab mỗi thứ và SHALL NOT thêm được; ⌃` và ⌘I SHALL mở tab của chúng. Nút **+** SHALL nằm trên tab Focus Tab hoặc Bookmarks đang mở (New Focus Tab ⌘⇧F, New Bookmarks list); Terminal và Inspector SHALL NOT có nút +. Tab mới SHALL nằm cuối nhóm của nó và được mở ngay. Mỗi tab Bookmarks SHALL là một danh sách Bookmark riêng; tab mới SHALL trống, kèm hướng dẫn cách thêm dòng.

Hàng tab SHALL là một hàng duy nhất, các tab ngăn nhau bằng vạch mảnh. Tab không mở SHALL chỉ hiện tên. Tab đang mở SHALL được gạch dưới màu nhấn. Nhóm đang mở (mọi Focus Tab, hoặc mọi tab Bookmarks, hoặc Terminal, hoặc Inspector) SHALL nằm trên nền trắng và chiếm hết phần rộng còn lại của hàng tab. Nhóm SHALL có một bộ nút chung ngay sau tab cuối của nhóm, tác động lên tab đang mở trong nhóm; hàng tab SHALL NOT có thông tin nào bên ngoài các tab. Inspector đang mở SHALL ghi Source File và đường dẫn của dòng đang xem ngay trong tab, nên Inspector ở dạng tab SHALL NOT có hàng tiêu đề riêng. Terminal ở dạng tab SHALL NOT có hàng tiêu đề riêng, và Terminal SHALL NOT hiện ô phiên (Device, user) vì nó chỉ có một.

Mọi tab SHALL chỉ hiện tên. Bộ nút chung của nhóm đang mở SHALL theo thứ tự: + (chỉ Focus Tab và Bookmarks), Split right, Dock (mở menu Float / Open in new window), Copy và ⋯ (chỉ Focus Tab và Bookmarks, cho các dòng của tab đó). Các nhóm (Focus Tab, Bookmarks, Inspector, và Terminal ở Live Log Space) SHALL luôn có mặt trên hàng tab, không nhóm nào đóng hẳn được. Nhóm Terminal SHALL chỉ có ở Live Log Space, SHALL chỉ có đúng một Terminal chạy trên Device của space, và SHALL NOT có cách thêm Terminal. Tab đang mở SHALL có nút × (Close, ⌘W) ngay sau tên chỉ khi nhóm của nó có từ hai tab trở lên; đóng SHALL bỏ tab đó và mở tab đầu của nhóm. Terminal và Inspector SHALL NOT có ×. Hàng tab SHALL NOT có nút ẩn Bottom View; việc ẩn/hiện Bottom View nằm ở thanh trạng thái và ⌘J. Tab không mở SHALL có bề rộng giới hạn, tên dài bị cắt bằng dấu …. Mỗi phần SHALL ở đúng một trong bốn chỗ: tab, split bên phải trong Bottom View, nổi trên cửa sổ, hoặc cửa sổ riêng; menu chuột phải trên tab SHALL có "Split right", "Float" và "Open in new window". Phần đang ở cửa sổ riêng SHALL để lại một chip ở hàng tab, bấm vào SHALL đưa nó về thành tab. Split SHALL làm được với mọi phần, kể cả Focus Tab và Bookmarks; phần split SHALL rời hàng tab, có thanh tiêu đề nhỏ ghi tên và "split" kèm nút đưa về tab và nút đóng split. Terminal và Inspector SHALL NOT nằm ở chỗ nào khác (trên Bottom View, dưới Main View hay trong dock phải).

Bottom View SHALL ẩn hoặc hiện bằng ⌘J, bằng nút Bottom View luôn có trên status bar của tab log (được tô khi Bottom View đang hiện), và bằng nút ẩn ở cuối hàng tab. Khi ẩn, Bottom View SHALL biến mất hẳn và Main View dùng hết chỗ; tab đang mở và phần split SHALL được giữ để lần hiện sau như cũ.

#### Scenario: Log Space tĩnh không có Terminal
- **WHEN** người dùng mở Static Log Space `db.log.1.gz`
- **THEN** hàng tab của Bottom View chỉ có Focus Tab, Bookmarks và Inspector; ⌃` không mở gì

#### Scenario: Thêm Bookmarks
- **WHEN** tab Bookmarks đang mở và người dùng bấm **+** trên tab đó
- **THEN** tab "Bookmarks 2" mở ngay sau "Bookmarks", trước Terminal, với danh sách trống

#### Scenario: Nút trên tab đang mở
- **WHEN** tab Terminal đang mở
- **THEN** tab Terminal không có ×, sau tên là nút Split right và Dock, không có +; các tab khác chỉ hiện tên

#### Scenario: Terminal là một tab
- **WHEN** người dùng nhấn ⌃` khi Bottom View đang ở Focus Tab 1
- **THEN** Bottom View chuyển sang tab Terminal, và tab Focus 1 vẫn còn trong hàng tab

#### Scenario: Bookmarks và Terminal cạnh nhau
- **WHEN** người dùng chuột phải tab Terminal, chọn "Split right", rồi bấm tab Bookmarks
- **THEN** Bookmarks ở bên trái và Terminal ở bên phải trong Bottom View

#### Scenario: Focus Tab cạnh Bookmarks
- **WHEN** Focus Tab 1 đang mở và người dùng chuột phải tab Bookmarks rồi chọn "Split right"
- **THEN** Focus Tab 1 ở bên trái, Bookmarks ở bên phải với thanh "Bookmarks split", và tab Bookmarks rời hàng tab

#### Scenario: Ẩn rồi hiện lại
- **WHEN** Bottom View đang ở Terminal, có Bookmarks split, và người dùng bấm nút Bottom View trên status bar hai lần
- **THEN** lần đầu Bottom View biến mất và Main View cao hết cửa sổ; lần sau Bottom View hiện lại với Terminal và Bookmarks split như trước

#### Scenario: Terminal ra cửa sổ riêng
- **WHEN** người dùng chọn "Open in new window" trên tab Terminal
- **THEN** Terminal mở trong một cửa sổ riêng, và hàng tab có chip "Terminal · own window"

### Requirement: Terminal Command chạy trên Device của Live Log Space
Một Terminal Command SHALL chạy ở đúng nơi Live Log Space lắng nghe: Device của nó, hoặc máy này với Local Live File; nó SHALL NOT hỏi chạy ở đâu. Script của lệnh SHALL được gửi qua kết nối của Device mỗi lần chạy (SSH và ADB chạy nó bằng `sh` từ stdin) và SHALL NOT được chép hay cài lên Device. Lệnh SHALL khai các Connection Type nó chạy được; ở Device khác kiểu nó SHALL NOT được gợi ý, và gõ tên nó SHALL báo lệnh không chạy trên Connection Type đó. Trong script, `{tên}` SHALL được thay bằng tham số cùng tên, rồi Device Variable cùng tên, rồi `{device}` và `{user}`; thiếu giá trị thì lệnh SHALL NOT chạy và Terminal SHALL nói thiếu giá trị nào. Lệnh có `confirm` SHALL hỏi trước khi chạy, câu hỏi ghi tên Device.

Gõ `/` trong Terminal SHALL mở danh sách các lệnh chạy được ở đây, mỗi lệnh kèm việc nó làm và tham số; Tab SHALL điền tên lệnh và ↑ SHALL lấy lệnh vừa chạy. Lệnh được ghim SHALL hiện thành chip ngay trên ô nhập; bấm chip SHALL chạy lệnh, hoặc điền nó vào ô nhập nếu lệnh cần tham số. Shortcut của Terminal Command SHALL chạy được từ bất cứ đâu trong Log Space; Terminal SHALL hiện nếu đang ẩn nhưng SHALL NOT lấy focus khỏi chỗ người dùng đang đọc. Chạy xong, Terminal SHALL chỉ ra các dòng log mà lệnh gây ra trong Log Space.

#### Scenario: Một script cho hai Device
- **WHEN** `/tail-errors` dùng `{log_dir}`, Device "prod-2" có `log_dir = /srv/api/logs` và "prod-3" có `log_dir = /opt/api/logs`, và người dùng chạy `/tail-errors` trong Live Log Space của từng Device
- **THEN** lệnh chạy trên prod-2 với `/srv/api/logs` và trên prod-3 với `/opt/api/logs`, không có bản script nào nằm trên hai máy đó

#### Scenario: Thiếu Device Variable
- **WHEN** Device "prod-4" không có `log_dir` và người dùng chạy `/tail-errors`
- **THEN** lệnh không chạy và Terminal ghi "/tail-errors needs log_dir: set it on prod-4"

#### Scenario: Lệnh không hợp Connection Type
- **WHEN** `/restart` chỉ khai SSH và Live Log Space nghe một Device ADB
- **THEN** `/restart` không có trong danh sách khi gõ `/`, cũng không có trong Command Palette

#### Scenario: Shortcut khi đang đọc log
- **WHEN** con trỏ đang ở Canvas, Bottom View đang ở Focus 1, và người dùng bấm Shortcut của `/restart api` (lệnh có `confirm`)
- **THEN** hệ thống hỏi "Restart api on prod-2?"; đồng ý thì Terminal hiện và chạy lệnh, còn focus vẫn ở Canvas

#### Scenario: Chip cần tham số
- **WHEN** người dùng bấm chip `/restart` đã ghim
- **THEN** ô nhập của Terminal có `/restart ` chờ tên service, và chưa có gì chạy
