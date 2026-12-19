## ADDED Requirements

### Requirement: Scope thu hẹp Main View, Filter thu hẹp Focus
Mỗi Log Space và mỗi File View SHALL có một Scope riêng, tách khỏi Filter. Main View SHALL chỉ hiện các dòng nằm trong Scope, theo Row Order. Bottom View SHALL luôn nằm trong Scope: mọi Focus Tab chỉ liệt kê dòng trong Scope. Filter và Search SHALL chỉ thu hẹp Bottom View và SHALL NOT bao giờ thu hẹp Main View. Scope SHALL NOT là một chế độ của Filter: hai thứ có hai tên, hai mục riêng trong context sidebar, hai chip riêng. Khi Scope rỗng, Main View SHALL hiện mọi dòng như trước.

#### Scenario: Scope ẩn một tag
- **WHEN** Scope ẩn tag `chatty`
- **THEN** Main View không còn dòng `chatty`, và không Focus Tab nào liệt kê dòng `chatty`

#### Scenario: Filter không đụng Main View
- **WHEN** Scope rỗng và Filter chỉ giữ `level` = `ERROR`
- **THEN** Main View vẫn hiện mọi dòng, còn Focus Tab chỉ liệt kê dòng `ERROR`

#### Scenario: Filter nằm trong Scope
- **WHEN** Scope ẩn module `Sidecar` và Filter giữ `level` = `ERROR`
- **THEN** Focus Tab liệt kê dòng `ERROR` không thuộc `Sidecar`

### Requirement: Mục Scope trong context sidebar
Context sidebar SHALL có các mục theo thứ tự Scope, Filter, Highlights, Columns. Đầu mục Scope SHALL ghi "Scope — what the Main View shows", đầu mục Filter SHALL ghi "Filter — what the Focus lists". Mục Scope SHALL có các cột riêng của nó, chọn từ cùng danh sách Filterable Column, cộng thẻ Message và thẻ Sources (chỉ ở Live Log Space). Mỗi Filter Value và Custom Value trong Scope SHALL có Value State Off, Show hoặc Hide với cùng quy tắc của Filter (ADR-0024). Scope SHALL NOT có Time Range. Danh sách giá trị của một cột trong Scope SHALL lấy từ mọi dòng của view.

#### Scenario: Thứ tự các mục
- **WHEN** người dùng mở context sidebar trên một Log Space
- **THEN** các mục là Scope, Filter, Highlights, Columns theo thứ tự đó

#### Scenario: Giữ hai app
- **WHEN** trong Scope người dùng đặt Show cho `app` = `checkout` và `app` = `payment`
- **THEN** Main View chỉ hiện dòng của hai app đó

#### Scenario: Không có Time Range
- **WHEN** người dùng mở mục Scope
- **THEN** mục không có From/To; Time Range chỉ nằm trong mục Filter

### Requirement: Thẻ Message trong Scope
Thẻ Message của Scope SHALL chỉ nhận text gõ tay, khớp kiểu "chứa", không phân biệt hoa thường theo Unicode, không regex, mỗi text có Value State Show hoặc Hide. Điều kiện trên MESSAGE SHALL xét message của Parent Line: Continuation Line SHALL theo Parent Line của nó vào hay ra khỏi Scope. Dòng trước timestamp đầu tiên (không có Parent Line) SHALL luôn nằm trong Scope.

#### Scenario: Ẩn heartbeat
- **WHEN** người dùng thêm `heartbeat` ở Hide trong thẻ Message của Scope
- **THEN** Main View không còn dòng nào có message chứa `heartbeat` hay `Heartbeat`

#### Scenario: Stack trace đi theo dòng cha
- **WHEN** Scope ẩn `heartbeat` và một dòng có `heartbeat` có ba Continuation Line
- **THEN** cả ba Continuation Line cũng rời Main View

#### Scenario: Continuation Line không bị cắt khỏi cha
- **WHEN** Scope ẩn `NullPointer` và chỉ một Continuation Line chứa `NullPointer`, còn Parent Line của nó thì không
- **THEN** dòng đó vẫn ở Main View cùng Parent Line

### Requirement: Chip Scope trên Main View
Khi Scope đang ẩn ít nhất một dòng, view bar của Main View SHALL hiện chip "Scope · <N> hidden · <P>% of lines", trong đó N là số giá trị và text đang Show hoặc Hide cộng số nguồn đang bỏ tick, và P là phần trăm dòng nằm ngoài Scope, làm tròn, ghi "<1%" khi nhỏ hơn 1%. Bấm chip SHALL mở context sidebar ở mục Scope. Khi Scope không ẩn dòng nào, chip SHALL NOT hiện. Chip của Filter ở status bar SHALL giữ nguyên và chỉ nói về Focus.

#### Scenario: Chip hiện
- **WHEN** Scope ẩn tag `chatty`, `BufferQueue` và text `heartbeat`, và 12% số dòng nằm ngoài Scope
- **THEN** view bar ghi "Scope · 3 hidden · 12% of lines"

#### Scenario: Mở Scope từ chip
- **WHEN** dock đang đóng và người dùng bấm chip Scope
- **THEN** dock mở ở mục Scope

#### Scenario: Scope rỗng
- **WHEN** Scope không có điều kiện nào
- **THEN** view bar không có chip Scope

### Requirement: Show all lines
Chip Scope, đầu mục Scope và Command Palette ("Scope: Show All Lines") SHALL có Show all lines, tạm dừng Scope cho cả Main View lẫn Bottom View. Khi đang dừng, các dòng ngoài Scope SHALL hiện ở Main View với màu chữ mờ và một vạch mờ ở Gutter, và chip SHALL ghi "Scope paused". Bấm lại SHALL áp dụng Scope. Mọi thay đổi điều kiện Scope SHALL áp dụng lại Scope. Việc tạm dừng SHALL NOT được giữ qua khởi động lại.

#### Scenario: Xem lại mọi dòng
- **WHEN** Scope ẩn tag `chatty` và người dùng chọn Show all lines
- **THEN** các dòng `chatty` hiện lại ở Main View với chữ mờ, và chip ghi "Scope paused"

#### Scenario: Đổi điều kiện khi đang dừng
- **WHEN** Scope đang dừng và người dùng ẩn thêm tag `ActivityManager`
- **THEN** Scope được áp dụng lại với cả `chatty` lẫn `ActivityManager`

### Requirement: Ẩn khỏi Main View từ một ô
Line Menu trên một ô có giá trị của một Filterable Column (không phải ô `_` của Continuation Line) SHALL có "Hide <cột> “<giá trị>”", đặt giá trị đó ở Hide trong Scope. Khi giá trị đã ở Hide trong Scope, mục SHALL ghi "Stop hiding <cột> “<giá trị>”" và đặt về Off. Selection Menu trên text chọn trong ô MESSAGE SHALL có "Hide lines containing “<text>”", thêm text đó vào thẻ Message của Scope ở Hide. Nhãn SHALL cắt giá trị dài hơn 40 ký tự bằng "…", còn điều kiện dùng giá trị đầy đủ. Thao tác SHALL NOT mở context sidebar khi nó đang đóng, SHALL báo một thông báo ngắn "Hidden from the Main View: <cột> “<giá trị>”", và ⌘Z SHALL đưa Scope về như trước.

#### Scenario: Ẩn chatty từ ô
- **WHEN** người dùng chuột phải lên ô `tag` = `chatty` trong Main View rồi chọn "Hide tag “chatty”"
- **THEN** mọi dòng `chatty` rời Main View và Bottom View, chip Scope hiện, và thông báo ghi "Hidden from the Main View: tag “chatty”"

#### Scenario: Undo
- **WHEN** người dùng vừa ẩn `chatty` từ ô rồi nhấn ⌘Z
- **THEN** các dòng `chatty` trở lại Main View và chip Scope biến mất

#### Scenario: Ẩn theo text đã chọn
- **WHEN** người dùng chọn `health check` trong một ô MESSAGE, chuột phải và chọn "Hide lines containing “health check”"
- **THEN** thẻ Message của Scope có `health check` ở Hide và các dòng đó rời Main View

#### Scenario: Ô của Continuation Line
- **WHEN** người dùng chuột phải lên ô `_` của một dòng stack trace
- **THEN** Line Menu không có mục Hide

### Requirement: Tick nguồn trong Sources là một phần của Scope
Trong Live Log Space, bỏ tick một nguồn trong Sources SHALL đặt Hide cho giá trị SOURCE của nó trong Scope, và tick lại SHALL đặt về Off. Mục Scope SHALL hiện cùng trạng thái ở thẻ Sources, và đổi ở một nơi SHALL đổi ở nơi kia. Nút Sources SHALL vẫn ghi "2 of 3" khi có nguồn bỏ tick. Nguồn bỏ tick SHALL vẫn được đọc. Filter SHALL NOT còn giữ điều kiện SOURCE do tick tạo ra.

#### Scenario: Bỏ tick một nguồn
- **WHEN** Live Log Space có ba nguồn và người dùng bỏ tick `worker.log`
- **THEN** dòng của `worker.log` rời Main View, thẻ Sources trong Scope cho thấy `worker.log` đang ẩn, chip Scope đếm nó, và nút Sources ghi "2 of 3"

#### Scenario: Tick lại từ mục Scope
- **WHEN** `worker.log` đang ẩn và người dùng đặt nó về Off trong mục Scope
- **THEN** `worker.log` được tick lại trong Sources và dòng của nó trở lại Main View

### Requirement: Scope được giữ qua khởi động lại
Scope của một Log Space và của một File View SHALL được lưu cùng trạng thái của view đó và khôi phục khi mở lại tab hoặc khởi động lại app. Source File Shown Alone SHALL dùng Scope của Log Space. Filter SHALL vẫn trống sau khi khởi động lại như trước.

#### Scenario: Khởi động lại
- **WHEN** Log Space "Phone" có Scope ẩn `chatty` và Filter giữ `level` = `ERROR`, rồi người dùng thoát và mở lại app
- **THEN** Main View của "Phone" vẫn không có dòng `chatty` và chip Scope hiện, còn Filter trống

### Requirement: Saved Scope theo Log Format
Đầu mục Scope SHALL có menu Saved Scopes: Save current Scope…, danh sách các Saved Scope của Log Format của view (đánh dấu cái đang khớp), Overwrite, Rename, Delete và Make default. Một Saved Scope SHALL là bản chép các điều kiện cột và text MESSAGE của Scope, không gồm điều kiện SOURCE, lưu cho toàn app theo Log Format như Highlight Template, và giữ qua khởi động lại. Áp dụng SHALL thay các điều kiện hiện có (giữ điều kiện SOURCE), bỏ cột view không có và báo số cột bị bỏ, giữ giá trị chưa thấy trong view; ⌘Z SHALL đưa về như trước. Xoá và Overwrite SHALL hoàn tác được. Agent SHALL NOT tạo, sửa hay xoá Saved Scope.

#### Scenario: Lưu và áp dụng ở Log Space khác
- **WHEN** người dùng lưu Scope ẩn `chatty` và `BufferQueue` thành "Quiet system" trong một Log Space đọc Logcat, rồi mở một Log Space Logcat khác và áp dụng "Quiet system"
- **THEN** Main View của Log Space thứ hai không còn dòng `chatty` hay `BufferQueue`

#### Scenario: Log Format khác
- **WHEN** người dùng mở menu Saved Scopes trong một Log Space đọc JSON Lines
- **THEN** "Quiet system" của Logcat không có trong danh sách

#### Scenario: Cột không có
- **WHEN** Saved Scope có điều kiện trên cột `pid` và view không có cột `pid`
- **THEN** các điều kiện khác được áp dụng và thông báo ghi một cột bị bỏ qua

### Requirement: Saved Scope mặc định
Mỗi Log Format SHALL có tối đa một Saved Scope mặc định (★). Một Log Space mới đọc với Log Format đó SHALL bắt đầu với Scope của Saved Scope mặc định, và chip Scope SHALL hiện ngay từ lần vẽ đầu. Log Space đã có Scope riêng SHALL NOT bị đổi khi người dùng đặt hay đổi Saved Scope mặc định.

#### Scenario: Log Space Logcat mới
- **WHEN** "Quiet system" là mặc định của Logcat và người dùng bắt đầu Follow logcat ở một Log Space mới
- **THEN** Main View không có dòng `chatty` từ dòng đầu, và chip Scope hiện

### Requirement: Điều hướng và vị trí trong Scope
Gutter SHALL vẫn hiện số dòng lưu trữ. Giữa hai dòng của cùng một file mà ở giữa có dòng ngoài Scope, Gutter SHALL vẽ một khấc nhỏ với tooltip "<N> lines outside the Scope". Go to line tới một dòng ngoài Scope SHALL tới dòng trong Scope kế sau nó và báo "Line <N> is outside the Scope" kèm nút Show all lines. Go to time SHALL tới dòng đầu tiên trong Scope có thời gian bằng hoặc sau mốc. Next/Previous Error, Warning, Break, Bookmark và Marker SHALL chỉ đi qua dòng trong Scope. Khi Scope đổi, dòng hiện tại SHALL được giữ nếu còn trong Scope, nếu không thì chuyển sang dòng trong Scope gần nhất sau nó.

#### Scenario: Go to line ngoài Scope
- **WHEN** dòng 4210 là dòng `chatty` bị Scope ẩn và người dùng Go to line 4210
- **THEN** dòng hiện tại là dòng trong Scope kế sau 4210, và thông báo ghi "Line 4210 is outside the Scope"

#### Scenario: Khấc ở Gutter
- **WHEN** dòng 101 tới 141 của `api.log` nằm ngoài Scope
- **THEN** giữa dòng 100 và 142 có một khấc, tooltip ghi "41 lines outside the Scope"

#### Scenario: Dòng hiện tại bị ẩn
- **WHEN** dòng hiện tại là một dòng `chatty` và người dùng ẩn `chatty` khỏi Scope
- **THEN** dòng hiện tại chuyển sang dòng trong Scope gần nhất sau nó

### Requirement: Đếm và hình vẽ theo Scope
Overview Ruler và Ruler Lens SHALL lấy trục dọc là các dòng của Main View (trong Scope), và các làn SHALL đếm trên dòng trong Scope đang qua Filter. Số lỗi và cảnh báo ở status bar SHALL đếm trên dòng trong Scope đang qua Filter. Time histogram, Time Gap và Time Delta SHALL tính trên dòng của Main View. Danh sách giá trị của Filter SHALL lấy từ dòng trong Scope.

#### Scenario: Lỗi bị Scope ẩn không được đếm
- **WHEN** file có 5 lỗi trong đó 2 lỗi thuộc module `Sidecar` và Scope ẩn `Sidecar`
- **THEN** status bar ghi 3 lỗi và làn Level của ruler chỉ có 3 lỗi

#### Scenario: Filter không còn giá trị bị Scope ẩn
- **WHEN** Scope ẩn tag `chatty`
- **THEN** cột `tag` của Filter không liệt kê `chatty`

### Requirement: Dòng mới của Live Log Space
Ở Live Log Space, mọi dòng SHALL vẫn được đọc và giữ trong Live Window và Remote Cache bất kể Scope. Dòng mới SHALL được xét Scope khi tới. Follow SHALL giữ dòng mới nhất trong Scope trong tầm nhìn. Số "New lines" và dấu Watch SHALL chỉ đếm dòng trong Scope. Đổi Scope SHALL xét lại các dòng đang giữ.

#### Scenario: Dòng ồn tới khi Follow
- **WHEN** Follow đang bật, Scope ẩn `chatty`, và 200 dòng `chatty` cùng 3 dòng khác tới
- **THEN** Main View thêm 3 dòng và vẫn ở cuối

#### Scenario: Bỏ ẩn sau đó
- **WHEN** các dòng `chatty` đó vẫn trong Live Window và người dùng bỏ ẩn `chatty`
- **THEN** chúng hiện ở Main View đúng chỗ theo Row Order

### Requirement: Compare, Copy as one file và chép dòng
Mỗi bên của Compare SHALL là các dòng của Run nằm trong Scope và qua Filter của Log Space bên đó. Copy as one file SHALL ghi mọi dòng đang giữ bất kể Scope và Filter, và Static Log Space mới SHALL bắt đầu với cùng Scope. Chép từ một Line Selection ở Main View SHALL chép các dòng đang hiện (trong Scope) kèm Continuation Line của chúng.

#### Scenario: Compare bỏ qua nhiễu
- **WHEN** Scope ẩn `heartbeat` và hai Run chỉ khác nhau ở số dòng `heartbeat`
- **THEN** Compare không báo khác biệt nào

#### Scenario: Copy as one file không mất dòng
- **WHEN** Scope ẩn `chatty` và người dùng chọn Copy as one file
- **THEN** file mới có cả dòng `chatty`, và Log Space mới mở với Scope ẩn `chatty`

### Requirement: Undo cho mọi thay đổi Scope
Mỗi thay đổi Scope (một giá trị, một text, một tick nguồn, áp dụng Saved Scope, Clear all, Show all lines) SHALL là một bước ⌘Z, kèm thông báo ngắn nói đã đổi gì. Clear all của mục Scope SHALL bỏ mọi điều kiện trừ tick nguồn, và SHALL hoàn tác được.

#### Scenario: Clear all
- **WHEN** Scope ẩn ba tag và một nguồn đang bỏ tick, và người dùng chọn Clear all trong mục Scope
- **THEN** ba tag hiện lại, nguồn vẫn bỏ tick, và ⌘Z đưa ba điều kiện trở lại

### Requirement: Agent đọc theo Scope
`get_state` SHALL trả Scope của view (các điều kiện, có đang dừng không, số dòng trong Scope và tổng số dòng). `read_rows` SHALL đánh số dòng như Main View (trong Scope) và SHALL nhận `scope: "all"` để đọc theo mọi dòng. `search_rows` SHALL tìm trong Scope, trừ khi có `scope: "all"`. Agent SHALL đổi được Scope qua Command như người dùng, và SHALL NOT đổi Saved Scope.

#### Scenario: Agent đọc mọi dòng
- **WHEN** Scope ẩn `chatty` và agent gọi `search_rows` tìm `chatty` với `scope: "all"`
- **THEN** kết quả có các dòng `chatty`
