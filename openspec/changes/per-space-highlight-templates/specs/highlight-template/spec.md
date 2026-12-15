## ADDED Requirements

### Requirement: Highlight Template theo Log Format
Hệ thống SHALL cho giữ Highlight Template: một danh sách Highlight Rule có tên, theo thứ tự ưu tiên, nằm dưới đúng một Log Format hoặc dưới Auto-detect, chung cho cả app và mọi Project. Tên Template SHALL không trùng trong cùng một format. Template SHALL NOT giữ trạng thái bật/tắt: mọi rule của Template đều bật.

#### Scenario: Chung cho mọi Project
- **WHEN** người dùng lưu Template "Crash" dưới Log Format "logcat" trong Project "Phone", rồi mở một Log Space logcat ở Project "Tablet"
- **THEN** picker Template của Log Space đó có "Crash"

#### Scenario: Template dưới Auto-detect
- **WHEN** Log Space "events" đọc bằng Auto-detect (JSON) và người dùng chọn "Lưu thành mẫu mới" với tên "JSON errors"
- **THEN** "JSON errors" nằm dưới mục Auto-detect của trang Log Formats

### Requirement: Format quyết định Template của Log Space
Template một Log Space dùng được SHALL là Template của format mà Log Space đang đọc: Log Space's Log Format với Log Space nhiều file, File's Own Log Format với Log Space một file, Auto-detect khi không có Log Format nào. Source File Shown Alone SHALL dùng danh sách Highlight Rule của Log Space, kể cả khi nó đọc bằng format khác; rule trên cột nó không có SHALL hiện mờ như mọi rule không áp được.

#### Scenario: Picker chỉ có Template của format
- **WHEN** có Template "Crash" dưới logcat và "5xx" dưới nginx, và người dùng mở picker Template của một Log Space logcat
- **THEN** picker có "Crash" và không có "5xx"

#### Scenario: Shown Alone bằng format khác
- **WHEN** Log Space logcat theo "Crash" có một Source File Shown Alone đọc bằng Log Format "plain"
- **THEN** view của file đó dùng các rule của "Crash", rule trên cột `tag` mà "plain" không có hiện mờ

### Requirement: Log Space theo một Template
Một Log Space SHALL hoặc theo một Template, hoặc có danh sách Highlight Rule của riêng nó. Log Space theo Template SHALL hiện đúng các rule của Template lúc này, nên Template đổi thì Log Space đổi theo ngay. Log Space mở lần đầu SHALL theo Template ★ của format; format không có ★ thì Log Space SHALL bắt đầu với danh sách riêng trống. Tiêu đề mục Highlights SHALL hiện tên Template đang theo, hoặc tên kèm ● khi đã sửa khỏi nó.

#### Scenario: Mở với ★
- **WHEN** logcat có Template ★ "Default" gồm `LEVEL = E` đỏ và người dùng mở một file logcat mới
- **THEN** Log Space theo "Default" và các hàng `E` được tô đỏ

#### Scenario: Format chưa có Template
- **WHEN** người dùng mở một file nginx và nginx chưa có Template nào
- **THEN** mục Highlights trống, không ghi tên Template nào

#### Scenario: Template đổi thì Log Space theo đổi
- **WHEN** "device-A" và "device-B" cùng theo "Crash", và người dùng lưu thêm rule `tag = ANR` vào "Crash" từ "device-A"
- **THEN** "device-B" có rule `tag = ANR` mà không cần làm gì

### Requirement: Sửa khỏi Template
Khi Log Space đang theo Template, thêm, xoá, sửa điều kiện, đổi màu, đổi thứ tự hay paste rule SHALL chép danh sách của Template vào Log Space rồi áp thay đổi; Log Space SHALL thôi theo Template và tiêu đề hiện tên Template kèm ●. Bật/tắt rule SHALL là của Log Space và SHALL NOT làm Log Space thôi theo Template; trạng thái tắt SHALL được giữ theo rule, qua lần khởi động, kể cả khi Template đổi. Template SHALL NOT bị đổi bởi việc sửa trong Log Space.

#### Scenario: Đổi màu
- **WHEN** "device-A" theo "Crash" và người dùng đổi màu rule `"FATAL"` từ đỏ sang tím
- **THEN** tiêu đề ghi "Crash ●", "FATAL" tím ở "device-A", và "Crash" cùng các Log Space khác theo nó vẫn đỏ

#### Scenario: Tắt rule không tách khỏi Template
- **WHEN** "device-A" theo "Crash" và người dùng tắt rule `LEVEL = W`
- **THEN** tiêu đề vẫn ghi "Crash" không có ●, và khi "Crash" thêm rule mới thì "device-A" có rule đó

### Requirement: Về lại mẫu, Lưu vào mẫu, Lưu thành mẫu mới
Khi Log Space đã sửa khỏi Template, mục Highlights SHALL có ba việc: "Về lại mẫu" bỏ danh sách riêng và theo lại Template; "Lưu vào mẫu" ghi danh sách của Log Space vào Template rồi theo lại nó, đổi luôn mọi Log Space đang theo Template đó; "Lưu thành mẫu mới" hỏi tên (gợi ý tên Template kèm số, ví dụ "Crash 2") rồi tạo Template mới dưới cùng format và theo nó. "Lưu thành mẫu mới" SHALL có cả khi Log Space đang theo Template hay có danh sách riêng không từ Template nào. Lưu SHALL NOT ghi trạng thái tắt vào Template. Cả ba việc SHALL Undo được; Undo "Lưu vào mẫu" SHALL trả Template về như trước, và các Log Space đang theo nó đổi theo.

#### Scenario: Lưu vào mẫu
- **WHEN** "device-A" là "Crash ●" có thêm rule `pid = 4412` và người dùng chọn "Lưu vào mẫu"
- **THEN** "Crash" có `pid = 4412`, tiêu đề "device-A" ghi "Crash" không có ●, và "device-B" đang theo "Crash" cũng có rule đó

#### Scenario: Undo Lưu vào mẫu
- **WHEN** người dùng nhấn ⌘Z ngay sau "Lưu vào mẫu"
- **THEN** "Crash" không còn `pid = 4412`, "device-B" cũng không, và "device-A" lại là "Crash ●" có rule đó

#### Scenario: Về lại mẫu
- **WHEN** "device-A" là "Crash ●" và người dùng chọn "Về lại mẫu"
- **THEN** "device-A" có đúng các rule của "Crash" và tiêu đề không có ●

#### Scenario: Rule đang tắt khi lưu
- **WHEN** "device-A" là "Crash ●" có rule `LEVEL = W` đang tắt và người dùng chọn "Lưu thành mẫu mới" tên "Quiet"
- **THEN** "Quiet" có `LEVEL = W` bật, còn ở "device-A" rule đó vẫn tắt

### Requirement: Giống hệt Template thì theo lại
Khi danh sách riêng của một Log Space đã sửa khỏi Template trở lại giống hệt Template (cùng rule, cùng màu, cùng thứ tự, không tính bật/tắt), Log Space SHALL tự theo lại Template đó và bỏ ●.

#### Scenario: Xoá rule vừa thêm
- **WHEN** "device-A" theo "Crash", người dùng thêm rule `pid = 4412` rồi xoá chính rule đó
- **THEN** tiêu đề ghi "Crash" không có ●

### Requirement: Báo khi Template đổi
Khi Template mà một Log Space đã sửa khỏi được đổi sau đó, mục Highlights của Log Space SHALL hiện dòng báo Template đã đổi với "Xem khác biệt", "Lấy bản mẫu" và "Bỏ qua"; khi mục đang thu gọn, tiêu đề mục SHALL có một chấm. Dòng của Log Space trên sidebar SHALL NOT có dấu gì cho việc này. "Xem khác biệt" SHALL liệt kê rule chỉ có ở Template (có "Thêm"), rule khác màu hay điều kiện giữa hai bên (có "Lấy"), và rule chỉ có ở Log Space; lấy từng rule SHALL Undo được. "Lấy bản mẫu" SHALL như "Về lại mẫu". "Bỏ qua" SHALL ẩn dòng báo, giữ qua lần khởi động, cho tới khi Template đổi lần nữa.

#### Scenario: Template đổi sau khi đã sửa
- **WHEN** "device-A" là "Crash ●" và người dùng lưu rule `tag = DEBUG_CRASH` vào "Crash" từ "device-B"
- **THEN** mục Highlights của "device-A" báo "Crash" đã đổi, và "device-A" chưa có rule đó

#### Scenario: Thêm một rule từ khác biệt
- **WHEN** người dùng mở "Xem khác biệt" ở "device-A" và bấm "Thêm" trên `tag = DEBUG_CRASH`
- **THEN** "device-A" có rule đó ở cuối danh sách và vẫn là "Crash ●" nếu còn khác Template

#### Scenario: Bỏ qua
- **WHEN** người dùng bấm "Bỏ qua", thoát rồi mở lại app
- **THEN** mục Highlights của "device-A" không còn dòng báo cho tới khi "Crash" đổi lần nữa

### Requirement: Chọn Template trong mục Highlights
Tiêu đề mục Highlights SHALL có picker liệt kê các Template của format của Log Space (★ đánh dấu mặc định, ✓ đánh dấu cái đang theo), "Chỉ Log Space này" (danh sách riêng trống), "Lưu thành mẫu mới…" và "Quản lý mẫu của ‹format›…" mở trang Log Formats của Settings ở format đó. Chọn một Template SHALL làm Log Space theo Template đó; khi Log Space đang có danh sách riêng thì danh sách đó SHALL bị bỏ, và việc chọn SHALL Undo được.

#### Scenario: Chuyển Template
- **WHEN** "device-A" theo "Crash" và người dùng chọn "Network" trong picker
- **THEN** "device-A" có các rule của "Network" và tiêu đề ghi "Network"

#### Scenario: Chọn khi đang ●
- **WHEN** "device-A" là "Crash ●" và người dùng chọn "Network" rồi nhấn ⌘Z
- **THEN** "device-A" lại là "Crash ●" với đúng danh sách riêng trước đó

### Requirement: Đổi format của Log Space
Khi format Log Space đọc đổi, Log Space đang theo Template SHALL chuyển sang theo Template ★ của format mới; format mới không có ★ thì Log Space SHALL có danh sách riêng trống. Log Space có danh sách riêng SHALL giữ danh sách đó, và SHALL NOT còn báo Template cũ đổi.

#### Scenario: Đang theo Template
- **WHEN** Log Space theo "Crash" của logcat và người dùng đổi Log Space's Log Format sang "plain" có ★ "Errors"
- **THEN** Log Space theo "Errors"

#### Scenario: Đang có danh sách riêng
- **WHEN** Log Space là "Crash ●" và người dùng đổi format sang "plain"
- **THEN** Log Space giữ đúng các rule riêng, các rule trên cột "plain" không có hiện mờ

### Requirement: Template mặc định
Mỗi format SHALL có tối đa một Template ★. Template đầu tiên được lưu dưới một format SHALL tự là ★. Đổi ★ SHALL chỉ áp cho Log Space mở sau đó; Log Space đang theo Template khác SHALL NOT đổi. Người dùng SHALL bỏ được ★, khi đó Log Space mở sau bắt đầu với danh sách riêng trống.

#### Scenario: Template đầu tiên
- **WHEN** nginx chưa có Template và người dùng lưu "5xx" từ một Log Space nginx
- **THEN** "5xx" là ★ của nginx

#### Scenario: Đổi ★
- **WHEN** "device-A" theo ★ "Default", và người dùng đặt ★ cho "Crash"
- **THEN** "device-A" vẫn theo "Default", và Log Space logcat mở sau đó theo "Crash"

### Requirement: Xoá Template
Xoá một Template SHALL cho mọi Log Space đang theo nó giữ các rule của nó thành danh sách riêng, và mục Highlights của chúng SHALL ghi Template đó đã bị xoá. Xoá SHALL hiện thông báo kèm Undo; Undo SHALL trả Template lại và các Log Space đó theo nó như trước. Log Space đã sửa khỏi Template bị xoá SHALL giữ danh sách riêng và không còn báo Template đổi.

#### Scenario: Xoá Template đang được theo
- **WHEN** "device-A" theo "Crash" và người dùng xoá "Crash" trong Settings
- **THEN** "device-A" vẫn có đúng các rule đó, mục Highlights ghi "Crash" đã bị xoá, và thông báo có Undo

### Requirement: Agent không sửa Template
Agent qua MCP SHALL đọc được danh sách Template của mỗi format, và SHALL NOT tạo, sửa, lưu vào, đổi tên, xoá hay đặt ★ cho Template.

#### Scenario: Agent đọc Template
- **WHEN** agent gọi `get_state` với include `log_formats`
- **THEN** mỗi Log Format có tên các Template của nó và Template nào là ★

### Requirement: Chuyển dữ liệu từ Highlight Rule của Project
Khi nạp dữ liệu lưu từ bản có Highlight Rule thuộc Project, mỗi Log Space của Project SHALL nhận một bản riêng của danh sách đó, giữ thứ tự, màu và trạng thái bật/tắt, không theo Template nào. Project có Highlight Rule mà không có Log Space nào SHALL có danh sách đó thành một Template dưới Auto-detect đặt tên theo Project (không là ★ nếu Auto-detect đã có ★). Thư viện Template SHALL bắt đầu trống ngoài các Template chuyển như vậy. Việc chuyển SHALL chạy một lần.

#### Scenario: Project có hai Log Space
- **WHEN** Project "Payment" có rule `MODULE = DB` cam và hai Log Space, rồi người dùng mở bản mới của app
- **THEN** cả hai Log Space có `MODULE = DB` cam như danh sách riêng, và sửa ở một Log Space không đổi Log Space kia

#### Scenario: Project không có Log Space
- **WHEN** Project "Old" có hai rule và không có Log Space nào
- **THEN** mục Auto-detect của trang Log Formats có Template "Old" gồm hai rule đó
