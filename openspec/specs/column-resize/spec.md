# column-resize Specification

## Purpose
TBD - created by archiving change column-resize. Update Purpose after archive.
## Requirements
### Requirement: Column Resize Handle trên mỗi cột trừ MESSAGE
Mỗi Column Header của Main View và của Bottom View SHALL có một Column Resize Handle ở cạnh phải của mọi cột trừ MESSAGE, đủ rộng để bấm trúng, với con trỏ col-resize khi chuột ở trên nó. MESSAGE SHALL NOT có tay nắm và SHALL luôn rộng bằng giá trị dài nhất của nó.

#### Scenario: Con trỏ trên tay nắm
- **WHEN** người dùng đưa chuột tới cạnh phải của header MODULE
- **THEN** con trỏ thành col-resize và một vạch mảnh hiện ở cạnh đó

#### Scenario: MESSAGE không có tay nắm
- **WHEN** người dùng đưa chuột tới cạnh phải của header MESSAGE
- **THEN** con trỏ không đổi thành col-resize và không kéo được gì

#### Scenario: Bottom View cũng có tay nắm
- **WHEN** người dùng đưa chuột tới cạnh phải của header LEVEL trong Bottom View
- **THEN** con trỏ thành col-resize

### Requirement: Kéo chỉ hiện vạch dẫn, thả mới đặt độ rộng
Khi người dùng kéo một Column Resize Handle, hệ thống SHALL chỉ hiện một vạch dẫn dọc chạy theo chuột trong view đang kéo, kèm độ rộng sẽ đặt; Column Header và các hàng SHALL đứng yên trong lúc kéo. Khi thả chuột, cột SHALL nhận độ rộng tại vạch dẫn, áp dụng một lần duy nhất. Esc trong lúc kéo SHALL hủy, không đổi độ rộng. Vạch dẫn SHALL NOT đi qua sàn độ rộng của cột.

#### Scenario: Thả để đặt độ rộng
- **WHEN** người dùng kéo tay nắm của MODULE sang trái 60 px rồi thả
- **THEN** trong lúc kéo các hàng không đổi, và sau khi thả MODULE hẹp đi 60 px ở cả Main View và Bottom View

#### Scenario: Esc hủy
- **WHEN** người dùng đang kéo tay nắm của MODULE và bấm Esc
- **THEN** vạch dẫn biến mất và MODULE giữ độ rộng cũ

#### Scenario: Không qua được sàn
- **WHEN** người dùng kéo tay nắm của LEVEL sang trái quá cạnh trái của cột
- **THEN** vạch dẫn dừng ở sàn độ rộng và thả ra thì LEVEL rộng đúng bằng sàn

### Requirement: Sàn, không trần, cắt bằng "…"
Độ rộng một cột SHALL NOT nhỏ hơn một sàn chung khoảng 40 px, chỉ để còn chỗ bấm tay nắm và mở menu header. Hệ thống SHALL NOT có độ rộng tối đa; cột rộng hơn view thì cuộn ngang. Cell hẹp hơn chữ của nó SHALL kết thúc bằng "…", tên cột ở Column Header cũng vậy. MESSAGE SHALL NOT bao giờ bị cắt.

#### Scenario: Cell bị cắt
- **WHEN** người dùng đặt MODULE hẹp hơn giá trị `com.example.payments.gateway`
- **THEN** cell hiện phần đầu của giá trị và kết thúc bằng "…", và cột kế tiếp vẫn bắt đầu đúng vị trí

#### Scenario: Tên cột bị cắt
- **WHEN** người dùng đặt TIMESTAMP ở sàn độ rộng
- **THEN** header hiện phần đầu của "TIMESTAMP" kết thúc bằng "…" và tay nắm vẫn kéo được

#### Scenario: Rộng hơn view
- **WHEN** người dùng kéo MODULE rộng hơn bề ngang Main View
- **THEN** MODULE nhận độ rộng đó và các cột sau nó cuộn ngang tới được

### Requirement: Auto-fit
Double-click một Column Resize Handle SHALL đưa cột về Auto-fit: rộng bằng giá trị dài nhất của cột trong cả Log Space, đã đếm khi index (không đọc lại dòng nào), không nhỏ hơn sàn và không nhỏ hơn tên cột ở header. Lệnh Command Palette "Columns: Auto-fit All" và mục "Auto-fit all columns" trong menu chuột phải của Column Header SHALL đưa mọi cột của Log Space về Auto-fit. Hệ thống SHALL NOT có chế độ ép mọi cột vừa bề ngang cửa sổ.

#### Scenario: Double-click về Auto-fit
- **WHEN** MODULE được đặt bằng tay hẹp hơn giá trị dài nhất và người dùng double-click tay nắm của nó
- **THEN** MODULE rộng bằng giá trị dài nhất của nó, không còn "…"

#### Scenario: Auto-fit All
- **WHEN** TIMESTAMP và MODULE được đặt bằng tay và người dùng chạy "Columns: Auto-fit All"
- **THEN** cả hai về Auto-fit

#### Scenario: Auto-fit không đọc lại file
- **WHEN** Log Space có hàng triệu dòng và người dùng double-click tay nắm của MODULE
- **THEN** MODULE đổi độ rộng ngay mà không đọc lại dòng nào

### Requirement: Cột Auto chỉ lớn dần, cột đặt tay giữ nguyên
Một cột chưa đặt bằng tay SHALL theo Auto-fit và SHALL rộng ra khi có giá trị dài hơn (Live, file lớn đang index dần). Cột Auto SHALL NOT tự hẹp lại, kể cả sau Clear hay khi bớt file, cho tới lần Auto-fit kế tiếp. Một cột đã đặt bằng tay SHALL giữ độ rộng đó khi có giá trị dài hơn, cho tới khi người dùng chọn Auto-fit.

#### Scenario: Live có giá trị dài hơn
- **WHEN** MODULE đang Auto và một dòng Live mới có MODULE dài hơn mọi giá trị trước
- **THEN** MODULE rộng ra vừa giá trị đó

#### Scenario: Clear không làm hẹp
- **WHEN** MODULE đang Auto và người dùng Clear một Live Log Space
- **THEN** MODULE giữ độ rộng cũ

#### Scenario: Cột đặt tay giữ nguyên
- **WHEN** MODULE được đặt bằng tay và một dòng mới có MODULE dài hơn
- **THEN** MODULE giữ độ rộng đã đặt và giá trị mới kết thúc bằng "…"

### Requirement: Độ rộng theo cỡ chữ
Khi Text Size hoặc Density đổi, cột Auto SHALL tính lại theo cỡ chữ mới, và cột đặt bằng tay SHALL đổi theo tỉ lệ cỡ chữ mới so với cỡ chữ lúc đặt, để vẫn chứa khoảng chừng ấy ký tự.

#### Scenario: Chữ lớn hơn
- **WHEN** MODULE được đặt bằng tay vừa 20 ký tự và người dùng tăng Text Size
- **THEN** MODULE rộng ra theo tỉ lệ và vẫn hiện khoảng 20 ký tự

### Requirement: Một độ rộng cho hai view, nhớ theo Log Space
Mỗi cột SHALL có một độ rộng chung cho Main View và Bottom View; kéo tay nắm ở view nào cũng đổi cho cả hai. Độ rộng đặt bằng tay SHALL được nhớ theo từng Log Space, SHALL được giữ qua lần mở lại app, và SHALL được giữ trong lúc cột bị ẩn. Một Log Space mới SHALL bắt đầu với mọi cột Auto. ⌘Z SHALL NOT hoàn tác việc đổi độ rộng; Auto-fit là cách quay lại.

#### Scenario: Kéo ở Bottom View
- **WHEN** người dùng kéo tay nắm của MODULE trong Bottom View rồi thả
- **THEN** MODULE ở Main View cũng nhận độ rộng đó

#### Scenario: Mở lại app
- **WHEN** người dùng đặt MODULE rộng 140 px ở "Checkout", thoát app rồi mở lại
- **THEN** MODULE ở "Checkout" vẫn rộng 140 px

#### Scenario: Hai Log Space khác độ rộng
- **WHEN** người dùng đặt MODULE bằng tay ở "Checkout" rồi chuyển sang "api-prod"
- **THEN** MODULE ở "api-prod" vẫn theo Auto-fit

#### Scenario: Ẩn rồi hiện lại
- **WHEN** MODULE được đặt rộng 140 px, người dùng tắt MODULE rồi bật lại
- **THEN** MODULE hiện lại rộng 140 px

#### Scenario: ⌘Z không hoàn tác
- **WHEN** người dùng vừa đổi độ rộng MODULE và bấm ⌘Z
- **THEN** MODULE giữ độ rộng mới

### Requirement: Cập nhật mượt khi có rất nhiều dòng
Việc đổi độ rộng SHALL tốn công theo số hàng đang hiện, không theo tổng số dòng: chỉ các hàng đang hiện được vẽ lại, và không dòng nào được đọc lại từ file. Các lần cột Auto rộng ra SHALL được gộp lại, áp dụng tối đa một lần mỗi frame. Khi độ rộng đổi, vị trí cuộn ngang SHALL được giữ, chỉ bị kẹp lại khi nội dung hẹp hơn chỗ đang cuộn tới; vị trí cuộn dọc SHALL NOT đổi.

#### Scenario: Thả chuột trong file triệu dòng
- **WHEN** Log Space có khoảng một triệu dòng và người dùng thả tay nắm của MODULE
- **THEN** độ rộng đổi trong khoảng một frame, dòng ở đầu view vẫn là dòng cũ

#### Scenario: Index dần không giật
- **WHEN** một file lớn đang được index dần và giá trị dài nhất của MODULE tăng nhiều lần trong một frame
- **THEN** MODULE rộng ra tối đa một lần trong frame đó

#### Scenario: Thu hẹp khi đang cuộn ngang tới cuối
- **WHEN** người dùng đã cuộn ngang tới cuối và thu hẹp MODULE
- **THEN** vị trí cuộn ngang bị kẹp về cuối nội dung mới, không để lại khoảng trống
