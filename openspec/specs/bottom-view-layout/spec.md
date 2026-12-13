# bottom-view-layout Specification

## Purpose
TBD - created by archiving change bottom-view-placement. Update Purpose after archive.
## Requirements
### Requirement: Ba chỗ đặt của một phần
Mỗi phần của Bottom View (Focus Tab, Bookmarks, Terminal, Inspector) SHALL ở đúng một trong các chỗ: Tab (trong hàng tab của Bottom View), Left hoặc Right (nửa trái hoặc nửa phải của Bottom View, cao bằng Bottom View), hoặc Window (một cửa sổ riêng của hệ điều hành). Hệ thống SHALL NOT có chỗ đặt nổi trên cửa sổ. Nhiều nhất một phần SHALL ở Left hoặc Right tại một lúc: đưa một phần vào Left hay Right SHALL đưa phần đang ở Left hay Right về Tab. Phần ở Left hay Right SHALL NOT còn trong hàng tab. Chỗ đặt của mỗi phần SHALL được nhớ cho toàn ứng dụng.

#### Scenario: Right
- **WHEN** Bottom View đang ở Focus Tab và người dùng đưa Inspector sang Right
- **THEN** Focus Tab ở bên trái, Inspector ở bên phải, và Inspector không còn trong hàng tab

#### Scenario: Left
- **WHEN** Bottom View đang ở Focus Tab và người dùng đưa Bookmarks sang Left
- **THEN** Bookmarks ở bên trái, Focus Tab ở bên phải

#### Scenario: Chỉ một phần split
- **WHEN** Inspector đang ở Right và người dùng đưa Terminal sang Left
- **THEN** Terminal ở Left, và Inspector trở lại là một tab

#### Scenario: Không có chỗ nổi
- **WHEN** người dùng mở menu chỗ đặt của bất kỳ phần nào
- **THEN** menu không có "Float" hay "Floating"

#### Scenario: Chỗ đặt cũ đã lưu
- **WHEN** lần chạy trước Inspector đang nổi và Terminal đang "Split right", và người dùng mở bản mới
- **THEN** Inspector là một tab và Terminal ở Right

### Requirement: Icon và menu chỗ đặt
Khung của nhóm đang mở trong hàng tab của Bottom View, và hàng tab của phần đang ở Left hay Right, SHALL có đúng một icon chỗ đặt. Bấm icon SHALL mở menu gồm "Left", "Right", "Open in new window", và "Back to tab" khi phần đó không ở Tab; mục ứng với chỗ đang dùng SHALL có dấu tích. Bấm icon SHALL NOT tự đổi kích thước hay chỗ đặt của phần. Khung SHALL NOT có nút riêng "Split right" hay "Dock". Menu chuột phải trên một tab của Bottom View SHALL có cùng các mục chỗ đặt. Với nhóm có nhiều tab (Focus Tab, Bookmarks), menu SHALL tác động lên tab đang mở của nhóm.

#### Scenario: Mở menu
- **WHEN** Inspector đang là tab đang mở và người dùng bấm icon chỗ đặt
- **THEN** menu có "Left", "Right" và "Open in new window", không có "Back to tab"

#### Scenario: Back to tab
- **WHEN** Inspector đang ở Right và người dùng bấm icon chỗ đặt ở hàng tab của nó rồi chọn "Back to tab"
- **THEN** Inspector trở lại hàng tab và Bottom View không còn chia đôi

#### Scenario: Open in new window
- **WHEN** người dùng chọn "Open in new window" cho Terminal
- **THEN** Terminal mở trong một cửa sổ riêng, và hàng tab có chip để đưa nó về

#### Scenario: Bấm icon không đổi gì
- **WHEN** người dùng bấm icon chỗ đặt rồi nhấn Esc
- **THEN** kích thước và chỗ đặt của mọi phần như trước

### Requirement: Kéo thả một phần
Kéo tay nắm của một phần rồi thả lên vùng tab, vùng Left hay vùng Right của Bottom View SHALL đặt phần đó ở đó. Thả ở bất kỳ chỗ nào khác SHALL để phần đó ở chỗ cũ.

#### Scenario: Thả vào Right
- **WHEN** người dùng kéo tay nắm của Inspector rồi thả lên vùng Right
- **THEN** Inspector ở Right

#### Scenario: Thả ra ngoài
- **WHEN** người dùng kéo tay nắm của Inspector rồi thả giữa Main View
- **THEN** Inspector ở lại chỗ cũ, không nổi

### Requirement: Lệnh dời Inspector và Terminal
Command Palette và trang Keymap SHALL có, cho Inspector và cho Terminal, các lệnh dời tới Tab, Left, Right và New Window. Hệ thống SHALL NOT có lệnh dời tới Floating. Shortcut người dùng đã gán cho lệnh "Split Right" SHALL áp dụng cho lệnh Right.

#### Scenario: Danh sách lệnh
- **WHEN** người dùng mở Command Palette và gõ "move inspector"
- **THEN** danh sách có bốn lệnh: to a Tab, to the Left, to the Right, to a New Window

### Requirement: Bottom View mặc định ẩn
Khi một Log Space được mở (lần đầu, mở lại sau khi đóng, hay sau khi app khởi động), Bottom View của nó SHALL ẩn và SHALL NOT chiếm chỗ. ⌘J và nút Bottom View ở status bar SHALL bật tắt Bottom View bất cứ lúc nào, kể cả khi Search rỗng và Filter không có điều kiện. Hàng tab của Bottom View SHALL NOT có nút ẩn Bottom View. Trạng thái hiện/ẩn SHALL được giữ khi người dùng chuyển sang tab Log Space khác rồi quay lại trong cùng một lần chạy app. Lệnh mở một phần cụ thể (⌘I cho Inspector, ⌃` cho Terminal, New Focus Tab) SHALL mở Bottom View ở phần đó. Phần đang ở Window SHALL NOT bị ẩn theo.

#### Scenario: Mở file
- **WHEN** người dùng mở `api.log` thành một Log Space mới
- **THEN** Main View chiếm hết vùng giữa, và Bottom View không hiện

#### Scenario: Bật khi chưa có gì
- **WHEN** Bottom View đang ẩn, Search rỗng, Filter không có điều kiện, và người dùng nhấn ⌘J
- **THEN** Bottom View hiện ra

#### Scenario: Hàng tab không có nút ẩn
- **WHEN** Bottom View đang hiện
- **THEN** hàng tab của nó không có nút ẩn, và nút Bottom View ở status bar ẩn nó khi được bấm

#### Scenario: Chuyển tab Log Space
- **WHEN** Bottom View của "Payment" đang hiện, người dùng sang "Auth" rồi quay lại "Payment"
- **THEN** Bottom View của "Payment" vẫn hiện

#### Scenario: Mở lại app
- **WHEN** Bottom View của "Payment" đang hiện, người dùng thoát app rồi mở lại
- **THEN** "Payment" mở ra với Bottom View ẩn

#### Scenario: ⌘I
- **WHEN** Bottom View đang ẩn và người dùng nhấn ⌘I
- **THEN** Bottom View hiện ra ở Inspector

### Requirement: Tự mở ở Search hoặc Filter đầu tiên
Trong mỗi lần mở một Log Space, Bottom View SHALL tự hiện đúng một lần, khi lần đầu tiên Search của Log Space từ rỗng thành khác rỗng, hoặc người dùng thêm một điều kiện Filter. Filter được khôi phục từ lần mở trước SHALL NOT làm Bottom View tự hiện. Sau khi Bottom View đã tự hiện, hoặc sau khi người dùng đã tự bật hay tắt nó, Bottom View SHALL NOT tự hiện lại trong lần mở đó.

#### Scenario: Search đầu tiên
- **WHEN** Log Space vừa mở, Bottom View đang ẩn, và người dùng gõ `timeout` vào ô Search
- **THEN** Bottom View hiện ra ở Focus Tab

#### Scenario: Filter đầu tiên
- **WHEN** Log Space vừa mở, Bottom View đang ẩn, và người dùng tích `ERROR` ở cột LEVEL trong mục Filter
- **THEN** Bottom View hiện ra ở Focus Tab

#### Scenario: Đã ẩn thì ở yên
- **WHEN** Bottom View đã tự hiện, người dùng nhấn ⌘J để ẩn, rồi đổi Search thành `refused`
- **THEN** Bottom View vẫn ẩn

#### Scenario: Filter khôi phục
- **WHEN** "Payment" được mở lại với Filter `level = ERROR` giữ từ lần trước
- **THEN** Bottom View ẩn cho tới khi người dùng gõ Search, thêm điều kiện Filter, hoặc nhấn ⌘J

