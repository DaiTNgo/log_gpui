## ADDED Requirements

### Requirement: Nhóm Patterns trong Bottom View
Bottom View SHALL có nhóm **Patterns** với đúng một tab, trong mọi Log Space (Static và Live). Nhóm SHALL NOT có nút `+` và SHALL NOT đóng được. Nhóm SHALL được đặt, chuyển cột, Split và mở cửa sổ riêng như mọi nhóm khác. Độ rộng tối thiểu của nó SHALL là 360. Command Palette SHALL có lệnh "Patterns: Show" mở Bottom View trên nhóm này.

#### Scenario: Mở từ Command Palette
- **WHEN** Bottom View đang ẩn và người dùng chạy "Patterns: Show"
- **THEN** Bottom View hiện, nhóm Patterns là nhóm đang mở trong cột của nó

#### Scenario: Không đóng được
- **WHEN** người dùng rê chuột lên tab Patterns
- **THEN** tab không hiện ×, và menu chuột phải không có "Close tab"

### Requirement: Một mẫu là gì
Với mỗi Parent Line, MESSAGE SHALL được **che** trước: UUID, hex từ tám ký tự, số kèm đơn vị dính liền, ngày và giờ (đúng hàm chuẩn hoá của Compare, không đổi), cộng giá trị sau `tên=` (tới dấu ngoặc đóng nếu bắt đầu bằng ngoặc; giá trị rỗng giữ nguyên) và URL hoặc path từ hai đoạn trở lên, đều thay bằng `∅`. MESSAGE đã che SHALL được tách thành các từ theo khoảng trắng và đưa vào một cây **Drain**: dòng được dẫn theo số từ rồi theo từ đầu tiên (từ đầu chứa `∅` hoặc chữ số đi chung một nhánh), và SHALL nhập vào mẫu giống nhất trong lá khi tỉ lệ từ cố định trùng vị trí trên tổng số từ đạt ngưỡng 0,5 (chỗ thay đổi của mẫu không tính là trùng); nếu không, nó SHALL thành mẫu mới. Mọi vị trí khác nhau giữa dòng và mẫu SHALL thành chỗ thay đổi `∅`; một mẫu SHALL chỉ trở nên tổng quát hơn, không bao giờ tách ra. Ngưỡng và độ sâu SHALL là hằng số của ứng dụng. Trong Static Log Space, dòng SHALL được đưa vào theo từng file theo thứ tự file của Log Space, mỗi file theo thứ tự dòng, bất kể Row Order; trong Live Log Space theo thứ tự nhận. LEVEL, MODULE và Source File SHALL NOT quyết định mẫu. Continuation Line SHALL NOT là mẫu riêng và SHALL NOT được đếm. MESSAGE SHALL được che và tách trọn vẹn, không cắt ở bất kỳ độ dài nào. MESSAGE rỗng SHALL là một mẫu "(empty message)".

#### Scenario: Khác số và UUID vẫn cùng mẫu
- **WHEN** có hai dòng `retry 3/5 after 214ms for order 7f3a9c2e-1b4d-4e8a-9f00-2c1d3e4f5a6b` và `retry 4/5 after 1.5s for order 0b1c2d3e-4f50-6172-8394-a5b6c7d8e9f0`
- **THEN** cả hai thuộc một mẫu `retry ∅/∅ after ∅ for order ∅` với số lần 2

#### Scenario: Từ thay đổi được gộp
- **WHEN** có hai dòng `user bob logged in` và `user alice logged in`
- **THEN** cả hai thuộc một mẫu `user ∅ logged in` với số lần 2

#### Scenario: Giá trị sau tên= và URL
- **WHEN** ba dòng là `request user=u41 path=/api/v1/orders/52`, `request user=u4 path=/api/v1/orders/7` và `request user=bob path=/api/v1/cart/3`
- **THEN** cả ba thuộc một mẫu `request user=∅ path=∅`

#### Scenario: Câu khác nhau không gộp
- **WHEN** có hai dòng `login ok for bob` và `login failed: quota exceeded`
- **THEN** đó là hai mẫu khác nhau

#### Scenario: Khác số từ không gộp
- **WHEN** có hai dòng `args: a b` và `args: a b c`
- **THEN** đó là hai mẫu khác nhau

#### Scenario: Không phụ thuộc Row Order
- **WHEN** người dùng đổi Row Order của một Static Log Space từ Auto sang Time
- **THEN** danh sách mẫu và văn bản của từng mẫu không đổi

#### Scenario: Khác LEVEL vẫn cùng mẫu
- **WHEN** cùng văn bản `cache miss for key ∅` xuất hiện ở một dòng INFO và một dòng ERROR
- **THEN** đó là một mẫu, số lần 2, cột Level ghi ERROR

#### Scenario: Stack trace không thành mẫu
- **WHEN** một dòng ERROR có 12 Continuation Line
- **THEN** danh sách chỉ đếm 1 lần cho mẫu của dòng ERROR, không có mẫu nào cho các dòng `at …`

### Requirement: Xem giá trị sau chỗ thay đổi
Bấm một chip `∅` trong hàng, hoặc **Show values** trong menu của hàng, SHALL mở danh sách giá trị dưới hàng: với mỗi chỗ thay đổi của mẫu, tối đa 10 giá trị gặp nhiều nhất kèm số lần và tỉ lệ, rồi "+n more values". Giá trị SHALL là văn bản thật ở vị trí đó của dòng (giá trị gốc cho chỗ đã che, từ gốc cho chỗ Drain gộp). Giá trị SHALL được đọc khi người dùng yêu cầu, chạy nền, từ các dòng của mẫu trong các dòng được đếm, tối đa 100 000 dòng; vượt quá thì danh sách SHALL ghi số dòng đã đọc trên tổng. Menu chuột phải của một giá trị SHALL có **Focus on this value** (thêm vào Filter điều kiện mẫu Show của chính mẫu đó với chỗ thay đổi ấy cố định bằng giá trị) và **Copy value**.

#### Scenario: Thấy hai lỗi bị gộp
- **WHEN** mẫu `connection ∅ by peer` gộp 12 dòng `closed` và 3 dòng `reset`, người dùng bấm chip `∅`
- **THEN** danh sách ghi `closed · 12 · 80%` và `reset · 3 · 20%`

#### Scenario: Chỉ xem một giá trị
- **WHEN** người dùng chọn Focus on this value trên `reset`
- **THEN** Focus Tab chỉ liệt kê 3 dòng `connection reset by peer`

### Requirement: Danh sách mẫu
Mỗi mẫu SHALL là một hàng gồm: số lần (kèm tỉ lệ trên số dòng được đếm), LEVEL cao nhất trong các dòng của nó (màu như Level Marker), văn bản mẫu, thời gian dòng đầu và dòng cuối, và một sparkline 32 cột theo thời gian. Văn bản mẫu SHALL là các từ cố định của mẫu, mỗi chỗ thay đổi hiện thành một chip `∅` mờ; nó SHALL nằm trên một dòng, SHALL NOT bị cắt và SHALL NOT xuống dòng: danh sách cuộn ngang. Sparkline SHALL trải trên khoảng thời gian của các dòng được đếm và SHALL được co theo giá trị lớn nhất của chính mẫu đó. Khi log không có timestamp, First và Last SHALL là số dòng và sparkline chia theo vị trí dòng. Đầu danh sách SHALL ghi số mẫu và số dòng được đếm. Danh sách SHALL được sắp theo số lần giảm dần mặc định, và người dùng SHALL sắp được theo Level (cao trước), First (mới nhất trước) hoặc Last (mới nhất trước) bằng cách bấm tiêu đề cột. Trường **Find in patterns** SHALL thu hẹp danh sách theo văn bản mẫu (chứa, không phân biệt hoa thường như Search) và SHALL NOT thu hẹp Main View hay Focus.

#### Scenario: Hàng của một mẫu
- **WHEN** mẫu `retry ∅/∅ after ∅` có 3 214 dòng trong 26 800 dòng được đếm, dòng đầu lúc 10:02:11, dòng cuối lúc 10:41:55, có một dòng ERROR
- **THEN** hàng ghi `3 214 · 12%`, `ERROR`, văn bản mẫu với ba chip `∅`, `10:02:11`, `10:41:55` và một sparkline

#### Scenario: MESSAGE dài không bị cắt
- **WHEN** một mẫu dài 6 000 ký tự
- **THEN** hàng hiện đủ 6 000 ký tự trên một dòng và người dùng cuộn ngang để đọc

#### Scenario: Sắp theo First
- **WHEN** người dùng bấm tiêu đề First
- **THEN** mẫu có dòng đầu muộn nhất đứng đầu

#### Scenario: Tìm trong danh sách
- **WHEN** người dùng gõ `timeout` vào Find in patterns
- **THEN** danh sách chỉ còn các mẫu có `timeout`, Main View và Focus Tab không đổi

### Requirement: Đếm trên Main View hoặc Focus
Mặc định Patterns SHALL đếm các Parent Line nằm trong Scope (các dòng Main View hiện). Công tắc **Main View | Focus** SHALL cho đếm trên các dòng trong Scope qua Filter (kể cả Time Range) và Search; Find Filter của Focus Tab SHALL NOT ảnh hưởng. Đổi Scope, Filter, Search hoặc công tắc SHALL đếm lại mà không đọc lại văn bản dòng. Công tắc SHALL được nhớ theo Log Space trong lần chạy ứng dụng và SHALL NOT được nhớ qua lần khởi động lại.

#### Scenario: Đếm trên Focus
- **WHEN** Filter có LEVEL = ERROR và người dùng chọn Focus
- **THEN** danh sách chỉ đếm các dòng ERROR trong Scope, và số lần, First, Last, sparkline đổi theo

#### Scenario: Đổi Filter không quét lại
- **WHEN** đang đếm trên Focus và người dùng thêm một giá trị MODULE vào Filter
- **THEN** danh sách đếm lại mà không có thanh tiến độ quét

### Requirement: Nhảy tới dòng của một mẫu
Chọn một hàng (bấm hoặc ↑↓) SHALL đưa dòng hiện tại của Main View tới dòng đầu tiên của mẫu trong các dòng được đếm; Inspector theo dòng đó. Khi danh sách đang giữ bàn phím, N hoặc ⏎ SHALL tới dòng tiếp theo của mẫu sau dòng hiện tại, ⇧N hoặc ⇧⏎ tới dòng trước; hết thì quay vòng và thanh trạng thái báo đã quay vòng. Bên hàng đang chọn SHALL ghi vị trí "k of n". Menu chuột phải của hàng SHALL có Go to first và Go to last. Mọi bước nhảy SHALL NOT thay đổi Scope, Filter, Search hay dòng nào được hiện.

#### Scenario: Dòng tiếp theo
- **WHEN** đã chọn một mẫu có 3 dòng, dòng hiện tại là dòng thứ nhất của nó, người dùng bấm N
- **THEN** dòng hiện tại là dòng thứ hai của mẫu và bên hàng ghi "2 of 3"

#### Scenario: Quay vòng
- **WHEN** dòng hiện tại là dòng cuối của mẫu và người dùng bấm N
- **THEN** dòng hiện tại về dòng đầu của mẫu và thanh trạng thái báo đã quay vòng

### Requirement: Hide pattern ghi vào Scope
Menu chuột phải của một hàng SHALL có **Hide pattern**: thêm vào Scope một điều kiện mẫu ở trạng thái Hide. Như mọi điều kiện của Scope, các Parent Line của mẫu và Continuation Line của chúng SHALL bị bỏ ngay và SHALL NOT được giữ khi đọc từ đó về sau. Việc này SHALL là một bước Undo và SHALL hiện toast nêu mẫu. Mẫu đã ẩn SHALL được liệt kê trong phần gập "Hidden by the Scope (n)" ở cuối danh sách, không có số lần, với **Show again** gỡ điều kiện. Khi điều kiện được gỡ (Undo hoặc Show again), dòng SHALL trở lại ở nơi đọc lại được (file, Remote File); với luồng một chiều chỉ dòng mới từ đó về sau được giữ. Dòng trước timestamp đầu tiên luôn ở trong Scope, nên mẫu chỉ gồm các dòng đó SHALL NOT có Hide pattern. Hàng "Other messages" SHALL NOT có Hide pattern.

#### Scenario: Ẩn nhiễu khỏi Main View
- **WHEN** người dùng chọn Hide pattern trên `heartbeat ok seq=∅`
- **THEN** mọi dòng của mẫu bị bỏ khỏi Main View, chip Scope tính thêm số dòng bị bỏ, và mẫu chuyển xuống phần "Hidden by the Scope"

#### Scenario: Undo
- **WHEN** vừa Hide pattern trên một Static Log Space và người dùng bấm ⌘Z
- **THEN** điều kiện bị gỡ, các dòng được đọc lại vào Main View và mẫu trở lại danh sách chính

#### Scenario: Luồng một chiều
- **WHEN** người dùng Hide pattern trên một Live Log Space đọc Logcat rồi bấm Show again
- **THEN** các dòng đã bị bỏ không trở lại; dòng mới của mẫu được giữ từ đó về sau

#### Scenario: Show again
- **WHEN** người dùng bấm Show again trên một mẫu trong phần đã ẩn
- **THEN** điều kiện mẫu bị gỡ khỏi Scope và các dòng đọc lại được trở lại Main View

### Requirement: Focus on pattern ghi vào Filter
Menu chuột phải của một hàng SHALL có **Focus on pattern**: thêm vào Filter một điều kiện mẫu ở trạng thái Show, nên Focus chỉ liệt kê các dòng của mẫu đó (cùng các mẫu khác đang Show). Nếu không Focus Tab nào đang hiện, Bottom View SHALL mở một Focus Tab như với điều kiện Filter đầu tiên. Khi điều kiện đã có, mục đó SHALL thành **Stop focusing**. Việc này SHALL là một bước Undo.

#### Scenario: Chỉ xem một mẫu
- **WHEN** người dùng chọn Focus on pattern trên `payment declined code=∅`
- **THEN** Focus Tab chỉ liệt kê các dòng của mẫu đó, Main View không đổi

### Requirement: Điều kiện mẫu trong Scope và Filter
Một **điều kiện mẫu** SHALL gồm một mẫu (các từ, có từ là chỗ thay đổi) và trạng thái Show hoặc Hide. Một dòng SHALL **khớp** điều kiện mẫu khi MESSAGE đã che của nó có cùng số từ và mọi từ cố định của điều kiện bằng từ ở cùng vị trí (chỗ thay đổi khớp mọi từ), bất kể dòng đang thuộc mẫu nào trong danh sách. Trong một Scope hoặc Filter, một dòng SHALL qua khi nó khớp một điều kiện đang Show (hoặc không có điều kiện nào Show) và không khớp điều kiện nào đang Hide; các điều kiện mẫu SHALL kết hợp với điều kiện của các cột khác bằng AND. Một Continuation Line SHALL theo Parent Line của nó. Phần Scope và phần Filter SHALL có thẻ **Patterns** liệt kê các điều kiện mẫu, mỗi điều kiện gỡ được; điều kiện mẫu SHALL NOT gõ tay được. Mẫu SHALL NOT là Filterable Column và SHALL NOT bị giới hạn 1000 giá trị. Điều kiện mẫu của Scope SHALL được thử khi dòng được đọc, như mọi điều kiện của Scope; điều kiện mẫu của Filter SHALL được thử trên các dòng đã giữ. Điều kiện mẫu của Scope và của Filter SHALL được nhớ qua lần khởi động lại cùng Scope và Filter, dưới dạng mẫu; Saved Scope SHALL mang theo điều kiện mẫu của Scope. Một điều kiện mà mẫu chưa có dòng nào SHALL được giữ và không khớp dòng nào.

#### Scenario: Scope nhớ mẫu đã ẩn
- **WHEN** người dùng ẩn một mẫu, thoát rồi mở lại ứng dụng và Log Space đó
- **THEN** mẫu vẫn bị ẩn khỏi Main View và thẻ Patterns của Scope vẫn liệt kê nó

#### Scenario: Filter nhớ mẫu
- **WHEN** người dùng Focus on pattern, thoát rồi mở lại ứng dụng và Log Space đó
- **THEN** Filter vẫn có điều kiện mẫu đó và Focus Tab chỉ liệt kê các dòng của mẫu

#### Scenario: Mẫu tổng quát hơn sau khi ẩn
- **WHEN** người dùng ẩn `user bob logged in` khi nó còn là một mẫu riêng, rồi dòng `user alice logged in` đến và mẫu thành `user ∅ logged in`
- **THEN** dòng của bob vẫn bị ẩn, dòng của alice vẫn hiện trong Main View

#### Scenario: Mẫu xuất hiện sau
- **WHEN** Scope có điều kiện Hide cho một mẫu chưa có dòng nào trong Live Log Space, rồi một dòng của mẫu đó đến
- **THEN** dòng đó không hiện trong Main View

### Requirement: New since
Đầu danh sách SHALL có trường **New since** nhận một thời điểm ở mọi dạng Go to Time đọc được. Mẫu có dòng đầu (trong các dòng được đếm) ở hoặc sau thời điểm đó SHALL mang nhãn **New**, và **Only new** SHALL thu hẹp danh sách chỉ còn chúng. Menu của trường SHALL có Since this tab was opened (chỉ ở Live Log Space), Since the last Break và Since the current line. Thời điểm không đọc được SHALL làm trường đỏ và không đánh dấu gì. Trường SHALL NOT được nhớ qua lần khởi động lại.

#### Scenario: Mẫu mới sau khi deploy
- **WHEN** người dùng gõ `10:30` vào New since và bật Only new
- **THEN** danh sách chỉ còn các mẫu có dòng đầu lúc 10:30 hoặc muộn hơn, mỗi mẫu mang nhãn New

#### Scenario: Từ lúc mở tab Live
- **WHEN** trong Live Log Space người dùng chọn Since this tab was opened
- **THEN** các mẫu có dòng đầu đến sau lúc tab bắt đầu đọc mang nhãn New

### Requirement: Đếm chạy nền và có giới hạn
Patterns SHALL NOT tính gì cho tới khi nhóm Patterns được hiện lần đầu trong Log Space, hoặc tới khi một điều kiện mẫu của Filter cần các nhóm của nó (điều kiện mẫu của Scope chỉ cần bước che, lúc đọc). Khi đó hệ thống SHALL đọc lại MESSAGE của các Parent Line bằng một Scan chạy nền, đưa vào cây Drain theo thứ tự file, có tiến độ ("counting… 38%"), cho kết quả dần dần và SHALL NOT chặn việc đọc, cuộn hay gõ. Hệ thống SHALL NOT giữ văn bản của dòng trong bộ nhớ; chỉ các mẫu được giữ. Một Log Space SHALL có tối đa 10 000 mẫu; dòng của mẫu mới sau giới hạn SHALL được đếm vào một hàng "Other messages", và đầu danh sách SHALL báo đã dừng ở 10 000 mẫu. Khi Filter đã lưu có điều kiện mẫu mà các nhóm chưa dựng xong, Focus SHALL thử từng dòng ở nền trong lúc chờ.

#### Scenario: File lớn
- **WHEN** người dùng mở nhóm Patterns trên một file 4 GB lần đầu
- **THEN** danh sách hiện dần với tiến độ, và Main View vẫn cuộn được trong lúc đó

#### Scenario: Quá nhiều mẫu
- **WHEN** log cho ra hơn 10 000 mẫu
- **THEN** danh sách có 10 000 mẫu cộng hàng "Other messages", và đầu danh sách báo đã dừng ở 10 000 mẫu

#### Scenario: Chưa mở thì không tốn gì
- **WHEN** người dùng mở một Log Space và chưa bao giờ hiện nhóm Patterns, Scope và Filter không có điều kiện mẫu
- **THEN** không có Scan nào cho Patterns chạy

### Requirement: Live cập nhật dần
Trong Live Log Space, các dòng mới SHALL được che, tách từ và đưa vào cây Drain ngoài UI thread cùng lúc lô dòng được đọc, và danh sách SHALL cập nhật số lần, Last, sparkline, văn bản mẫu và mẫu mới tối đa bốn lần mỗi giây. Dòng rời Live Window SHALL bị trừ khỏi mẫu của nó; mẫu không còn dòng nào SHALL rời danh sách trừ khi một điều kiện mẫu nêu nó. Khi con trỏ đang ở trên danh sách, thứ tự hàng SHALL giữ nguyên và một chip "Re-sort" SHALL hiện. Khi Log Space bị Pause, danh sách SHALL NOT đổi.

#### Scenario: Dòng mới tăng số lần
- **WHEN** 50 dòng mới của mẫu `GET /api/cart/∅ ∅` đến
- **THEN** trong vòng 250 ms số lần của mẫu tăng 50 và Last là thời gian dòng mới nhất

#### Scenario: Dòng rời Live Window
- **WHEN** mọi dòng của một mẫu rời Live Window và không có điều kiện mẫu nào nêu nó
- **THEN** mẫu rời danh sách

#### Scenario: Giữ thứ tự khi đang trỏ
- **WHEN** con trỏ ở trên danh sách và một mẫu bên dưới vượt số lần của mẫu bên trên
- **THEN** thứ tự không đổi và chip "Re-sort" hiện; bấm chip thì sắp lại
