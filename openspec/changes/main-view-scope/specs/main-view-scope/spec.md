## ADDED Requirements

### Requirement: Scope lọc dòng lúc nạp
Mỗi Log Space và mỗi File View SHALL có một Scope riêng, tách khỏi Filter. Mỗi dòng đọc từ một nguồn SHALL được xét Scope ngay khi tới, trước khi được lưu. Chỉ dòng nằm trong Scope SHALL được giữ (index, Live Window, Remote Cache, bộ nhớ) và đi tiếp vào Main View, Filter, Search, Focus, Bookmark, Compare và MCP. Dòng ngoài Scope SHALL bị bỏ và SHALL NOT được lưu ở bất kỳ đâu. Continuation Line SHALL theo Parent Line của nó: được giữ hay bị bỏ cùng Parent Line. Dòng trước timestamp đầu tiên (không có Parent Line) SHALL luôn được giữ. File gốc trên đĩa hay trên máy xa SHALL NOT bị app sửa hay xoá. Khi Scope rỗng, mọi dòng SHALL được giữ như trước.

#### Scenario: Dòng ồn không được giữ
- **WHEN** Scope ẩn tag `chatty` và Logcat gửi 200 dòng `chatty` cùng 3 dòng khác
- **THEN** chỉ 3 dòng được giữ và hiện ở Main View; 200 dòng `chatty` không có trong Live Window, Remote Cache hay bộ nhớ

#### Scenario: Stack trace đi theo dòng cha
- **WHEN** Scope ẩn text `heartbeat` và một dòng có `heartbeat` có ba Continuation Line
- **THEN** cả bốn dòng đều bị bỏ

#### Scenario: Scope rỗng
- **WHEN** Scope không có điều kiện nào
- **THEN** mọi dòng được giữ và Main View hiện mọi dòng như trước

### Requirement: Filter thu hẹp Focus trên dòng đã giữ
Filter và Search SHALL chỉ thu hẹp Bottom View, trên các dòng đã giữ, và SHALL NOT bao giờ làm Main View mất dòng. Scope SHALL NOT là một chế độ của Filter: hai thứ có hai tên, hai mục riêng trong context sidebar, hai chip riêng.

#### Scenario: Filter không đụng Main View
- **WHEN** Scope rỗng và Filter chỉ giữ `level` = `ERROR`
- **THEN** Main View vẫn hiện mọi dòng, còn Focus Tab chỉ liệt kê dòng `ERROR`

#### Scenario: Filter trên dòng đã giữ
- **WHEN** Scope ẩn module `Sidecar` và Filter giữ `level` = `ERROR`
- **THEN** Focus Tab liệt kê dòng `ERROR` không thuộc `Sidecar`, vì dòng `Sidecar` chưa từng được giữ

### Requirement: Mục Scope trong context sidebar
Context sidebar SHALL có các mục theo thứ tự Scope, Filter, Highlights, Columns. Đầu mục Scope SHALL ghi "Scope — which lines are kept", đầu mục Filter SHALL ghi "Filter — what the Focus lists". Mục Scope SHALL có các cột riêng của nó, chọn từ các Filterable Column, cộng thẻ Message và thẻ Sources (chỉ ở Live Log Space). Mỗi giá trị trong Scope SHALL có Value State Off, Show hoặc Hide với cùng quy tắc của Filter (ADR-0024). Scope SHALL NOT có Time Range. Danh sách giá trị của một cột trong Scope SHALL lấy từ các dòng đã giữ cộng các giá trị đã có điều kiện trong Scope, kể cả giá trị đang Hide.

#### Scenario: Thứ tự các mục
- **WHEN** người dùng mở context sidebar trên một Log Space
- **THEN** các mục là Scope, Filter, Highlights, Columns theo thứ tự đó

#### Scenario: Chỉ giữ hai app
- **WHEN** trong Scope người dùng đặt Show cho `app` = `checkout` và `app` = `payment`
- **THEN** chỉ dòng của hai app đó được giữ

#### Scenario: Giá trị đang ẩn vẫn bỏ ẩn được
- **WHEN** `chatty` đang Hide trong Scope nên không còn dòng `chatty` nào được giữ
- **THEN** cột `tag` của mục Scope vẫn liệt kê `chatty` ở Hide để người dùng đặt về Off

### Requirement: Thẻ Message trong Scope
Thẻ Message của Scope SHALL chỉ nhận Custom Value gõ tay, khớp kiểu "chứa", không phân biệt hoa thường theo Unicode, không regex, mỗi text có Value State Show hoặc Hide. Điều kiện trên MESSAGE SHALL xét message của Parent Line.

#### Scenario: Bỏ heartbeat
- **WHEN** người dùng thêm `heartbeat` ở Hide trong thẻ Message của Scope
- **THEN** dòng có message chứa `heartbeat` hay `Heartbeat` không còn được giữ

#### Scenario: Continuation Line không bị cắt khỏi cha
- **WHEN** Scope ẩn `NullPointer` và chỉ một Continuation Line chứa `NullPointer`, còn Parent Line của nó thì không
- **THEN** dòng đó vẫn được giữ cùng Parent Line

### Requirement: Nới Scope đọc lại nguồn đọc lại được
Khi Scope được nới (bỏ một Hide, thêm một Show, xoá điều kiện, tắt Scope), các nguồn đọc lại được (file local, Local Live File, file trong archive đã mở, Remote File) SHALL được đọc lại trong nền để giữ các dòng nay nằm trong Scope, theo đúng Row Order, giữ dòng hiện tại. Các luồng chỉ chảy một lần (Logcat, Remote Command, Terminal Log Space, Browser Console) SHALL chỉ nhận các dòng mới tới từ lúc đó; dòng đã bỏ SHALL NOT quay lại. Remote File SHALL chỉ lấy lại được phần mà máy xa còn giữ.

#### Scenario: File tĩnh
- **WHEN** Scope ẩn `chatty` trên một file `.log` local rồi người dùng bỏ ẩn `chatty`
- **THEN** app đọc lại file và các dòng `chatty` hiện ở Main View đúng chỗ

#### Scenario: Logcat
- **WHEN** Scope ẩn `chatty` trong một Live Log Space Logcat rồi người dùng bỏ ẩn `chatty`
- **THEN** chỉ các dòng `chatty` tới sau đó được giữ, và các dòng `chatty` trước đó không quay lại

### Requirement: Thu hẹp Scope bỏ dòng đang giữ
Khi Scope được thu hẹp, các dòng đang giữ nay nằm ngoài Scope SHALL bị bỏ ngay khỏi bộ nhớ, index, Live Window và Remote Cache, không hỏi xác nhận, với mọi loại nguồn. Thông báo ngắn của thay đổi SHALL ghi số dòng đã bỏ.

#### Scenario: Thu hẹp trên Logcat
- **WHEN** Live Log Space Logcat đang giữ 1 204 dòng `chatty` và người dùng chọn "Hide tag “chatty”"
- **THEN** 1 204 dòng bị bỏ ngay, không có hộp hỏi, và thông báo ghi "Not kept from now: tag “chatty” · 1 204 lines dropped"

#### Scenario: Thu hẹp trên file tĩnh
- **WHEN** một file `.log` local đang hiện dòng `chatty` và người dùng chọn "Hide tag “chatty”"
- **THEN** các dòng `chatty` bị bỏ ngay

### Requirement: Hint riêng của Scope và Filter
Mục Scope và mục Filter SHALL mỗi mục có một dòng hint riêng, chữ mờ, ngay dưới đầu mục, luôn hiện:
- Scope: "Lines outside the Scope are not kept. Files are read again when you widen it; Logcat, commands, terminals and browser consoles only get new lines."
- Filter: "Narrows only the Focus below. The Main View keeps every kept line."
Hint SHALL NOT là hộp hỏi hay thanh có nút, và SHALL NOT chặn thao tác nào. Hint của Scope SHALL chỉ nhắc tới loại nguồn mà Log Space đang có (ví dụ chỉ "Files are read again when you widen it." khi Log Space chỉ có file).

#### Scenario: Hai hint khác nhau
- **WHEN** người dùng mở context sidebar trên một Live Log Space Logcat
- **THEN** mục Scope có hint nói dòng ngoài Scope không được giữ và Logcat chỉ nhận dòng mới, còn mục Filter có hint nói Filter chỉ thu hẹp Focus

#### Scenario: Log Space chỉ có file
- **WHEN** Log Space chỉ có file `.log` local
- **THEN** hint của Scope không nhắc tới Logcat hay command

### Requirement: Chip Scope trên Main View
Khi Scope có điều kiện, view bar của Main View SHALL hiện chip "Scope · <N> hidden · <D> lines dropped", trong đó N là số giá trị và text đang Show hoặc Hide cộng số nguồn đang bỏ tick, và D là số dòng đã bỏ kể từ khi view được nạp, viết theo dạng số của app. Bấm chip SHALL mở context sidebar ở mục Scope. Khi Scope không có điều kiện, chip SHALL NOT hiện. Chip của Filter ở status bar SHALL giữ nguyên và chỉ nói về Focus.

#### Scenario: Chip hiện
- **WHEN** Scope ẩn tag `chatty`, `BufferQueue` và text `heartbeat`, và 18 204 dòng đã bị bỏ
- **THEN** view bar ghi "Scope · 3 hidden · 18 204 lines dropped"

#### Scenario: Mở Scope từ chip
- **WHEN** dock đang đóng và người dùng bấm chip Scope
- **THEN** dock mở ở mục Scope

### Requirement: Show all lines tắt Scope từ lúc đó
Chip Scope, đầu mục Scope và Command Palette ("Scope: Show All Lines") SHALL có Show all lines, tắt Scope mà giữ các điều kiện. Khi tắt, mọi dòng mới tới SHALL được giữ, và các nguồn đọc lại được SHALL được đọc lại như khi nới Scope; dòng đã bỏ của luồng chỉ chảy một lần SHALL NOT quay lại. Chip SHALL ghi "Scope off". Bật lại SHALL áp dụng Scope như một lần thu hẹp. Mọi thay đổi điều kiện Scope SHALL bật lại Scope. Trạng thái tắt SHALL NOT được giữ qua khởi động lại.

#### Scenario: Tắt Scope trên Logcat
- **WHEN** Scope ẩn `chatty` trong một Logcat và người dùng chọn Show all lines
- **THEN** chip ghi "Scope off", các dòng `chatty` mới tới được giữ, còn các dòng `chatty` trước đó không có

### Requirement: Bỏ dòng khỏi Scope từ một ô
Line Menu trên một ô có giá trị của một Filterable Column (không phải ô `_` của Continuation Line) SHALL có "Hide <cột> “<giá trị>”", đặt giá trị đó ở Hide trong Scope. Selection Menu trên text chọn trong ô MESSAGE SHALL có "Hide lines containing “<text>”", thêm text đó vào thẻ Message của Scope ở Hide. Nhãn SHALL cắt giá trị dài hơn 40 ký tự bằng "…", còn điều kiện dùng giá trị đầy đủ. Thao tác SHALL NOT mở context sidebar khi nó đang đóng, SHALL theo requirement "Thu hẹp Scope bỏ dòng đang giữ", và SHALL báo một thông báo ngắn "Not kept from now: <cột> “<giá trị>”" kèm số dòng đã bỏ khi có.

#### Scenario: Bỏ chatty từ ô của file tĩnh
- **WHEN** người dùng chuột phải lên ô `tag` = `chatty` của một file `.log` rồi chọn "Hide tag “chatty”"
- **THEN** mọi dòng `chatty` rời Main View và Bottom View, chip Scope hiện, và thông báo ghi "Not kept from now: tag “chatty”"

#### Scenario: Bỏ theo text đã chọn
- **WHEN** người dùng chọn `health check` trong một ô MESSAGE, chuột phải và chọn "Hide lines containing “health check”"
- **THEN** thẻ Message của Scope có `health check` ở Hide và các dòng đó không còn được giữ

#### Scenario: Ô của Continuation Line
- **WHEN** người dùng chuột phải lên ô `_` của một dòng stack trace
- **THEN** Line Menu không có mục Hide

### Requirement: Tick nguồn trong Sources là một phần của Scope
Trong Live Log Space, bỏ tick một nguồn trong Sources SHALL đặt Hide cho giá trị SOURCE của nó trong Scope: dòng của nguồn đó SHALL không còn được giữ, theo các requirement thu hẹp và nới Scope. Tick lại SHALL đặt về Off. Mục Scope SHALL hiện cùng trạng thái ở thẻ Sources, và đổi ở một nơi SHALL đổi ở nơi kia. Nút Sources SHALL vẫn ghi "2 of 3" khi có nguồn bỏ tick. Filter SHALL NOT còn giữ điều kiện SOURCE do tick tạo ra.

#### Scenario: Bỏ tick một Remote File
- **WHEN** Live Log Space có ba nguồn và người dùng bỏ tick Remote File `worker.log`
- **THEN** dòng của `worker.log` không còn được giữ, thẻ Sources trong Scope cho thấy `worker.log` đang Hide, chip Scope đếm nó, và nút Sources ghi "2 of 3"

#### Scenario: Tick lại
- **WHEN** `worker.log` đang bỏ tick và người dùng tick lại nó
- **THEN** app đọc lại `worker.log` phần máy xa còn giữ, và dòng của nó trở lại Main View

### Requirement: Undo cho mọi thay đổi Scope
Mỗi thay đổi Scope (một giá trị, một text, một tick nguồn, áp dụng Saved Scope, Clear all, Show all lines) SHALL là một bước ⌘Z, kèm thông báo ngắn. Undo SHALL đưa điều kiện Scope về như trước; dòng được lấy lại SHALL theo requirement "Nới Scope đọc lại nguồn đọc lại được", nên dòng đã bỏ của luồng chỉ chảy một lần SHALL NOT quay lại. Clear all của mục Scope SHALL bỏ mọi điều kiện trừ tick nguồn.

#### Scenario: Undo trên file tĩnh
- **WHEN** người dùng vừa ẩn `chatty` trên một file `.log` rồi nhấn ⌘Z
- **THEN** Scope không còn điều kiện `chatty`, và app đọc lại file nên các dòng `chatty` quay lại

#### Scenario: Undo trên Logcat
- **WHEN** người dùng vừa ẩn `chatty` trong một Logcat rồi nhấn ⌘Z
- **THEN** Scope không còn điều kiện `chatty`, các dòng `chatty` mới tới được giữ, còn các dòng đã bỏ không quay lại

### Requirement: Scope được giữ qua khởi động lại
Scope của một Log Space và của một File View SHALL được lưu cùng trạng thái của view và áp dụng khi mở lại tab hoặc khởi động lại app, trước khi đọc dòng đầu tiên. Source File Shown Alone SHALL dùng Scope của Log Space. Filter của view SHALL được giữ theo cùng cách (xem `log-filter`); Search SHALL NOT được giữ.

#### Scenario: Khởi động lại
- **WHEN** Log Space "Phone" có Scope ẩn `chatty` và Filter giữ `level` = `ERROR`, rồi người dùng thoát và mở lại app
- **THEN** khi đọc lại, dòng `chatty` không được giữ, chip Scope hiện, Filter vẫn giữ `level` = `ERROR`, và ô Search trống

### Requirement: Saved Scope theo Log Format
Đầu mục Scope SHALL có menu Saved Scopes: Save current Scope…, danh sách các Saved Scope của Log Format của view (đánh dấu cái đang khớp), Overwrite, Rename, Delete và Make default. Một Saved Scope SHALL là bản chép các điều kiện cột và text MESSAGE của Scope, không gồm điều kiện SOURCE, lưu cho toàn app theo Log Format như Highlight Template, và giữ qua khởi động lại. Áp dụng SHALL thay các điều kiện hiện có (giữ điều kiện SOURCE), bỏ cột view không có và báo số cột bị bỏ, và theo các requirement thu hẹp và nới Scope. Xoá và Overwrite SHALL hoàn tác được. Agent SHALL NOT tạo, sửa hay xoá Saved Scope.

#### Scenario: Lưu và áp dụng ở Log Space khác
- **WHEN** người dùng lưu Scope ẩn `chatty` và `BufferQueue` thành "Quiet system" trong một Log Space Logcat, rồi áp dụng "Quiet system" ở một Log Space Logcat khác
- **THEN** Log Space thứ hai không còn giữ dòng `chatty` hay `BufferQueue`

#### Scenario: Log Format khác
- **WHEN** người dùng mở menu Saved Scopes trong một Log Space đọc JSON Lines
- **THEN** "Quiet system" của Logcat không có trong danh sách

### Requirement: Saved Scope mặc định
Mỗi Log Format SHALL có tối đa một Saved Scope mặc định (★). Một Log Space mới đọc với Log Format đó SHALL bắt đầu với Scope của Saved Scope mặc định, áp dụng từ dòng đầu tiên, và chip Scope SHALL hiện từ lần vẽ đầu. Log Space đã có Scope riêng SHALL NOT bị đổi khi người dùng đặt hay đổi Saved Scope mặc định.

#### Scenario: Logcat mới
- **WHEN** "Quiet system" là mặc định của Logcat và người dùng bắt đầu Follow logcat ở một Log Space mới
- **THEN** không dòng `chatty` nào được giữ từ dòng đầu, và chip Scope hiện

### Requirement: Số dòng và điều hướng
Với dòng đọc từ file (file local, Local Live File, archive, Remote File), Gutter SHALL hiện số dòng gốc của file, nên số có khoảng nhảy ở chỗ dòng bị bỏ; giữa hai dòng của cùng một file có dòng bị bỏ ở giữa, Gutter SHALL vẽ một khấc với tooltip "<N> lines not kept (outside the Scope)". Với luồng không có số dòng gốc (Logcat, Remote Command, Terminal Log Space, Browser Console), Gutter SHALL đánh số liên tục trên các dòng đã giữ. Go to line tới một dòng không được giữ SHALL tới dòng đã giữ kế sau nó và báo "Line <N> is outside the Scope". Go to time SHALL tới dòng đã giữ đầu tiên có thời gian bằng hoặc sau mốc. Khi Scope đổi, dòng hiện tại SHALL được giữ nếu còn, nếu không thì chuyển sang dòng đã giữ gần nhất sau nó.

#### Scenario: Số gốc của file
- **WHEN** dòng 101 tới 141 của `api.log` nằm ngoài Scope
- **THEN** Gutter hiện 100 rồi 142, giữa hai dòng có một khấc với tooltip "41 lines not kept (outside the Scope)"

#### Scenario: Số của Logcat
- **WHEN** Scope ẩn `chatty` trong một Logcat
- **THEN** các dòng đã giữ được đánh số 1, 2, 3… liên tục

#### Scenario: Go to line ngoài Scope
- **WHEN** dòng 4210 của `api.log` nằm ngoài Scope và người dùng Go to line 4210
- **THEN** dòng hiện tại là dòng đã giữ kế sau 4210, và thông báo ghi "Line 4210 is outside the Scope"

### Requirement: Mọi thứ đếm trên dòng đã giữ
Overview Ruler, Ruler Lens, số lỗi và cảnh báo ở status bar, time histogram, Time Gap, Time Delta, Search, Bookmark, Marker, Compare, Copy as one file và các tool MCP (`get_state`, `read_rows`, `search_rows`) SHALL chỉ thấy các dòng đã giữ. Danh sách giá trị của Filter SHALL lấy từ các dòng đã giữ. Một dòng của Bookmark hay Marker bị bỏ khi Scope thu hẹp SHALL hiện trong Bookmark là "no longer held", như dòng rời Live Window. `get_state` SHALL trả các điều kiện Scope và số dòng đã bỏ. Agent SHALL đổi được Scope qua Command như người dùng.

#### Scenario: Lỗi bị Scope bỏ không được đếm
- **WHEN** file có 5 lỗi trong đó 2 lỗi thuộc module `Sidecar` và Scope ẩn `Sidecar`
- **THEN** status bar ghi 3 lỗi và làn Level của ruler chỉ có 3 lỗi

#### Scenario: Bookmark mất dòng
- **WHEN** Bookmark 2 có một dòng `chatty` và người dùng ẩn `chatty` khỏi Scope
- **THEN** thẻ của Bookmark 2 ghi dòng đó là "no longer held"

#### Scenario: Copy as one file
- **WHEN** Scope ẩn `chatty` và người dùng chọn Copy as one file
- **THEN** file mới chỉ có các dòng đã giữ, và Log Space mới mở với cùng Scope
