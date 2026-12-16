## ADDED Requirements

### Requirement: Agent Group trên thanh tab
Hệ thống SHALL vẽ các tab của một agent thành một Agent Group trên thanh tab, sau các tab của người dùng: một chip mang tên client MCP và một màu, theo sau là các Agent Tab của nhóm. Hai Agent Group SHALL có hai màu khác nhau. Bấm chip SHALL thu gọn hoặc mở lại nhóm; nhóm thu gọn SHALL chỉ còn chip. Chip SHALL hiện dấu đang làm trong khi một lời gọi của agent đó đang chạy, và SHALL NOT xô các tab khác khi dấu đó hiện hay mất.

#### Scenario: Agent mở tab đầu tiên
- **WHEN** người dùng có hai tab "api-prod" và "worker", và client "Claude Code" mở một Agent Tab trên "api-prod"
- **THEN** thanh tab hiện "api-prod", "worker", rồi chip "Claude Code" và một tab "api-prod" thuộc nhóm đó, và tab đang hiện của người dùng không đổi

#### Scenario: Thu gọn nhóm
- **WHEN** nhóm "Claude Code" có ba tab và người dùng bấm chip của nhóm
- **THEN** ba tab của nhóm không còn trên thanh tab, chip vẫn còn, và agent vẫn thao tác được trên ba tab đó

#### Scenario: Agent đang làm
- **WHEN** agent gọi `search_rows` trên Log Space 2 triệu hàng
- **THEN** chip của nhóm hiện dấu đang làm cho tới khi lời gọi trả về, và vị trí các tab khác không đổi

### Requirement: Agent Tab là view riêng
Mỗi Agent Tab SHALL giữ riêng Search Expression, công tắc Regex, Filter, Time Range, cột đang hiện, hàng đang chọn, các Focus Tab và Focus Find của chúng, và Highlight Rule của riêng nó (`SpaceHighlights`, chép từ Log Space của người dùng lúc Agent Tab mở: cùng nguồn Template hay danh sách riêng, cùng các rule đang tắt). Thay đổi các thứ đó trên một Agent Tab SHALL NOT đổi tab của người dùng hay Agent Tab khác trên cùng Log Space, và ngược lại. Agent SHALL NOT sửa Highlight Template: chỉ Highlight Rule của tab đích. Agent Tab SHALL hiện cùng các dòng của Log Space như tab của người dùng, kể cả dòng mới của Live Log Space, và SHALL NOT làm app đọc lại file. Dock, bố cục Bottom View và chỗ đặt Inspector SHALL là của cửa sổ, không theo Agent Tab.

#### Scenario: Hai Filter trên một Log Space
- **WHEN** người dùng đang lọc "api-prod" chỉ còn `level` = `ERROR`, và agent đặt Filter `level` = `WARN` trên Agent Tab của "api-prod"
- **THEN** tab của người dùng vẫn chỉ có hàng ERROR, và Agent Tab chỉ có hàng WARN

#### Scenario: Dòng Live mới
- **WHEN** Live Log Space "gw-01" nhận 50 dòng mới trong khi cả người dùng và agent có tab trên nó
- **THEN** cả hai tab đều có 50 dòng đó, và Device chỉ có một kết nối nghe log

#### Scenario: Highlight riêng của Agent Tab
- **WHEN** Log Space "api-prod" của người dùng theo Template "Default", Agent Tab của nó mở, rồi agent thêm một Highlight Rule `timeout` trên Agent Tab
- **THEN** Agent Tab có thêm rule đó (tách khỏi Template, theo Own), còn tab của người dùng và Template "Default" không đổi

#### Scenario: Bố cục không đổi khi ghé xem
- **WHEN** người dùng đang để Right Sidebar mở ở mục Filter và bấm vào một Agent Tab
- **THEN** Right Sidebar vẫn mở ở mục Filter, và hiện Filter của Agent Tab đó

### Requirement: Agent Tab chạy khi không hiện
Agent SHALL thao tác được trên Agent Tab không nằm trên màn hình: đặt Search, Filter, chọn hàng, đi tới Match, lỗi hay Bookmark kế tiếp. Agent Tab SHALL giữ hàng đang chọn giữa các lời gọi. Một lượt Search trên Agent Tab SHALL NOT huỷ lượt Search đang chạy của người dùng hay của Agent Tab khác. Agent Tab không được xem SHALL theo rule 44 như tab của người dùng: giữa các lời gọi nó là Warm Tab hoặc Dormant Tab, và chỉ đọc file trong lúc một lời gọi có đích là nó đang chạy (xem `live-tab-watch`, requirement "Agent Tab theo rule 44").

#### Scenario: Đi tới lỗi kế tiếp trong nền
- **WHEN** người dùng đang xem tab "worker", Agent Tab trên "api-prod" đang ở hàng 100, hàng ERROR kế tiếp là 250, và agent chạy `navigate.next_error` trên Agent Tab đó hai lần
- **THEN** hàng đang chọn của Agent Tab là 250 rồi tới hàng ERROR sau đó, và tab "worker" vẫn đang hiện với hàng đang chọn không đổi

#### Scenario: Hai lượt Search cùng lúc
- **WHEN** người dùng vừa gõ Search "timeout" trên Log Space 2 triệu hàng và agent đặt Search "panic" trên Agent Tab của cùng Log Space
- **THEN** cả hai lượt Search đều chạy xong và mỗi tab có Matches của riêng nó

#### Scenario: Người dùng đóng tab của mình
- **WHEN** người dùng đóng tab "api-prod" trong khi nhóm "Claude Code" còn một Agent Tab trên "api-prod"
- **THEN** agent vẫn đọc và tìm được trên Agent Tab đó; app không đọc lại file khi Log Space còn là Warm Tab

### Requirement: Người dùng xem và sửa Agent Tab
Bấm một Agent Tab SHALL hiện nó như một tab log thường và cập nhật trực tiếp khi agent thao tác. Người dùng SHALL sửa được Search, Filter, cột và hàng đang chọn của Agent Tab; hệ thống SHALL NOT khoá Agent Tab, và thay đổi sau cùng SHALL là trạng thái của tab.

#### Scenario: Xem agent làm
- **WHEN** người dùng đang xem một Agent Tab và agent đặt Filter `tag` = `billing` trên tab đó
- **THEN** Main View và mục Filter đổi theo ngay, không cần bấm lại

#### Scenario: Người dùng sửa giữa chừng
- **WHEN** agent đã đặt Search "panic" trên Agent Tab, rồi người dùng gõ Search "oom" trên tab đó, rồi agent gọi `get_state` với tab đó
- **THEN** kết quả ghi Search là "oom"

### Requirement: Follow agent
Mỗi Agent Group SHALL có công tắc "Follow agent" trên chip, mặc định tắt. Khi tắt, hệ thống SHALL NOT đổi tab đang hiện vì một lời gọi của agent có đích là Agent Tab. Khi bật, mỗi lời gọi có thay đổi của agent đó trên một Agent Tab SHALL hiện tab đó. Người dùng tự bấm sang tab khác SHALL tắt Follow agent.

#### Scenario: Mặc định không giật màn hình
- **WHEN** người dùng đang xem tab "worker" và agent mở Agent Tab rồi đặt Filter trên đó
- **THEN** tab "worker" vẫn đang hiện

#### Scenario: Đi theo agent
- **WHEN** Follow agent đang bật và agent chạy `navigate.next_error` trên Agent Tab thứ hai của nhóm
- **THEN** Agent Tab thứ hai được hiện với hàng lỗi đó trong Main View

#### Scenario: Người dùng rời đi
- **WHEN** Follow agent đang bật và người dùng bấm tab "worker"
- **THEN** Follow agent tắt và tab "worker" vẫn hiện khi agent thao tác tiếp

### Requirement: Apply to my view
Agent Tab SHALL có nút "Apply to my view". Bấm nút SHALL chép Filter, Time Range, Search Expression, công tắc Regex, cột đang hiện và toàn bộ Highlight của Agent Tab (nguồn Template hay danh sách riêng, cùng các rule đang tắt) sang tab của người dùng trên cùng Log Space (mở tab đó nếu chưa có) và hiện tab đó. Việc chép SHALL là một bước Undo duy nhất cho cả Filter, Search, cột và Highlight; Status bar SHALL báo việc đã làm kèm Undo; Undo SHALL trả tab của người dùng về như trước.

#### Scenario: Lấy kết quả về
- **WHEN** Agent Tab trên "api-prod" có Filter `level` = `ERROR` và Search "billing", và người dùng bấm "Apply to my view"
- **THEN** tab "api-prod" của người dùng được hiện với Filter `level` = `ERROR` và Search "billing", và Agent Tab không đổi

#### Scenario: Lấy cả Highlight
- **WHEN** Agent Tab trên "api-prod" có Highlight Rule riêng `timeout` và rule `INFO` tắt, và người dùng bấm "Apply to my view"
- **THEN** tab "api-prod" của người dùng có đúng danh sách rule và công tắc đó, cùng Filter và Search, trong một bước Undo

#### Scenario: Undo
- **WHEN** người dùng bấm Undo trên status bar ngay sau "Apply to my view"
- **THEN** tab "api-prod" của người dùng có lại Filter, Search, cột và Highlight như trước khi bấm

### Requirement: Giới hạn số nhóm và tab
Hệ thống SHALL cho tối đa 4 Agent Group cùng lúc và tối đa 8 Agent Tab trong một nhóm. Mở quá giới hạn SHALL bị từ chối với lỗi nói giới hạn nào đã chạm và cần đóng gì, và SHALL NOT mở gì.

#### Scenario: Tab thứ chín
- **WHEN** nhóm "Claude Code" đã có 8 Agent Tab và agent gọi `open_tab`
- **THEN** tool trả lỗi nói nhóm đã có 8 tab và cần đóng bớt, và số tab của nhóm vẫn là 8

### Requirement: Vòng đời của Agent Group
Agent Group SHALL ở lại, với chip ở trạng thái nghỉ, khi client MCP ngắt kết nối. Một client gửi lại mã nhóm SHALL dùng tiếp được nhóm và các Agent Tab của nó. Người dùng SHALL đóng được một Agent Tab hoặc cả nhóm; đóng nhóm SHALL đóng mọi Agent Tab của nó, và lời gọi sau đó với mã nhóm ấy SHALL nhận lỗi nói nhóm đã đóng. Agent Group và Agent Tab SHALL NOT được lưu qua lần khởi động sau.

#### Scenario: Client nối lại
- **WHEN** client "Claude Code" ngắt kết nối khi nhóm có hai Agent Tab, rồi nối lại và gọi `list_tabs` với mã nhóm cũ
- **THEN** kết quả có hai Agent Tab đó với Filter và Search như trước

#### Scenario: Người dùng đóng nhóm
- **WHEN** người dùng đóng nhóm "Claude Code" rồi agent gọi `run_command` với một Agent Tab của nhóm đó
- **THEN** tool trả lỗi nói nhóm đã đóng và không Command nào chạy

#### Scenario: Mở lại app
- **WHEN** người dùng thoát app khi nhóm "Claude Code" còn ba Agent Tab rồi mở lại
- **THEN** thanh tab chỉ có các tab của người dùng

### Requirement: Người dùng biết agent đã làm gì lên thứ của mình
Khi một lời gọi của agent đổi tab của người dùng (đích `user`) hoặc đổi thứ dùng chung (dòng của Log Space, file của Log Space, Log Format, Highlight Rule, Device, Settings), status bar SHALL hiện tên agent và việc đã làm, kèm Undo khi việc đó có Undo. Thay đổi chỉ nằm trong Agent Tab SHALL NOT hiện thông báo. Bookmark và Marker do agent tạo SHALL hiện ở mọi view của Log Space và SHALL ghi tên agent đã tạo.

#### Scenario: Agent Clear một Live Log Space
- **WHEN** agent chạy `live.clear` trên Live Log Space "gw-01" mà người dùng cũng đang mở
- **THEN** status bar hiện "Claude Code cleared gw-01"

#### Scenario: Việc trong nhóm không báo
- **WHEN** agent đặt Filter trên một Agent Tab
- **THEN** status bar không hiện thông báo mới

#### Scenario: Bookmark của agent
- **WHEN** agent tạo Bookmark trên hàng 250 của "api-prod" từ Agent Tab
- **THEN** Bookmarks Tab của người dùng có thẻ đó, ghi là do "Claude Code" tạo
