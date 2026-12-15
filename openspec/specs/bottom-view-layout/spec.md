# bottom-view-layout Specification

## Purpose
TBD - created by archiving change bottom-view-placement. Update Purpose after archive.
## Requirements
### Requirement: Ba chỗ đặt của một phần
Mỗi phần của Bottom View (Focus Tab, Bookmarks, Terminal, Inspector) SHALL ở đúng một trong các chỗ: Tab (trong hàng tab của Bottom View), Left hoặc Right (cột bên trái hoặc bên phải của Bottom View, cao bằng Bottom View), hoặc Window (một cửa sổ riêng của hệ điều hành). Hệ thống SHALL NOT có chỗ đặt nổi trên cửa sổ. Bất kỳ số phần nào cũng có thể ở Left hoặc Right cùng lúc, xếp cạnh nhau từ trái sang phải theo thứ tự chung (`order`) của Bottom View. Phần ở Left hay Right SHALL NOT còn trong hàng tab. Chỗ đặt của mỗi phần và thứ tự chung (`order`) của bốn phần SHALL được nhớ cho toàn ứng dụng; lệnh "Reset Panel Layout" SHALL đưa mọi phần về Tab theo thứ tự mặc định `Focus, Bookmarks, Terminal, Inspector`.

#### Scenario: Right
- **WHEN** Bottom View đang ở Focus Tab và người dùng đưa Inspector sang Right
- **THEN** Focus Tab ở bên trái, Inspector ở bên phải, và Inspector không còn trong hàng tab

#### Scenario: Left
- **WHEN** Bottom View đang ở Focus Tab và người dùng đưa Bookmarks sang Left
- **THEN** Bookmarks ở bên trái, Focus Tab ở bên phải

#### Scenario: Nhiều phần ở hai bên cùng lúc
- **WHEN** Inspector đang ở Right và người dùng đưa Bookmarks sang Left
- **THEN** Bookmarks ở Left, hàng tab còn lại ở giữa, và Inspector vẫn ở Right

#### Scenario: Không có chỗ nổi
- **WHEN** người dùng mở menu chỗ đặt của bất kỳ phần nào
- **THEN** menu không có "Float" hay "Floating"

#### Scenario: Chỗ đặt và thứ tự đã lưu
- **WHEN** người dùng sắp thứ tự `Bookmarks, Focus, Inspector, Terminal`, đặt Bookmarks ở Left, thoát rồi mở lại ứng dụng
- **THEN** Bookmarks vẫn ở Left và thứ tự các nhóm được giữ nguyên như trước khi thoát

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
Nhấn giữ (`~200ms`) tại chỗ hoặc nhấn kéo vượt ngưỡng (`8pt`) trực tiếp trên vùng tab của bất kỳ khung nhóm nào (cả trong hàng tab lẫn ở cột Left/Right, trừ trên các nút hành động và khi đang sửa tên danh sách Bookmarks) SHALL đưa cả nhóm đó vào chế độ kéo mà không cần tay nắm `⋮⋮` rời. Bấm thả nhanh và nhấp đúp SHALL giữ nguyên hành vi chuyển tab và đổi tên danh sách.

Trong suốt khi con trỏ di chuyển ở chế độ kéo, Bottom View SHALL cập nhật bố cục trực tiếp (live relayout) ngay lập tức và SHALL NOT hiển thị lớp phủ vùng thả tĩnh chờ nhả chuột:
- Khi con trỏ trượt trên đường ray hàng tab và vượt qua tâm (50% độ rộng) của một khung nhóm kế bên trong hàng tab, hai khung nhóm SHALL đổi chỗ ngay lập tức trong `order`.
- Khi nhóm đang kéo ở Tab (và hàng tab còn ít nhất một nhóm có mặt khác) được kéo vào vùng mép ngoài Trái / Phải của Bottom View hoặc xuống nửa Trái / Phải vùng thân, nhóm đó SHALL tách ngay thành cột Left / Right và các cột SHALL chia lại độ rộng ngay lập tức.
- Khi con trỏ kéo một cột vượt qua tâm (50% độ rộng) của một cột bên khác, hai cột SHALL đổi chỗ ngay lập tức. Khi nhóm đang kéo là nhóm duy nhất có mặt trong Tab và vượt qua tâm một cột ở Left hay Right, cột bên đó SHALL chuyển sang vế đối diện để hai cột đổi chỗ trên màn hình mà nhóm đang kéo vẫn giữ chỗ đặt Tab (luôn duy trì cột hàng tab làm điểm neo).
- Khi kéo một cột ở Left hay Right đi vào đường ray hàng tab (hoặc đi qua vùng đệm vào thân cột Tab), nhóm đó SHALL gộp ngay về lại thành khung nhóm trên hàng tab tại vị trí tương ứng.

Thả chuột ở bất kỳ đâu SHALL chốt bố cục đang hiển thị trên màn hình và lưu xuống cấu hình. Nhấn `Esc` (hoặc khi hệ thống hủy thao tác chạm) trong lúc đang kéo SHALL hoàn tác ngay về đúng bố cục trước lúc bắt đầu kéo.

#### Scenario: Nhấn giữ nhấc nhóm và bấm nhanh vẫn chuyển tab
- **WHEN** Focus Tab đang mở, người dùng bấm thả nhanh vào tab "Bookmarks"
- **THEN** nhóm Bookmarks mở ra mà không đổi thứ tự khung; còn khi nhấn giữ trên khung "Bookmarks" quá 200ms thì khung sáng viền kéo để sẵn sàng di chuyển

#### Scenario: Kéo đổi thứ tự các khung ngay trên hàng tab
- **WHEN** hàng tab đang có `[Focus] [Bookmarks] [Inspector]` và người dùng nắm kéo khung Bookmarks sang trái vượt qua tâm khung Focus (chưa thả chuột)
- **THEN** hàng tab cập nhật ngay thành `[Bookmarks] [Focus] [Inspector]` trước cả khi người dùng thả chuột

#### Scenario: Kéo sang phải tách thành cột Right ngay lập tức
- **WHEN** mọi nhóm đang ở hàng tab và người dùng nắm kéo khung Inspector sang vùng mép phải của Bottom View (đang giữ chuột)
- **THEN** Inspector tách ngay thành island ở Right và chia sẻ độ rộng với cột hàng tab ngay trong lúc đang kéo

#### Scenario: Gộp cột bên về lại hàng tab
- **WHEN** Inspector đang ở Right và người dùng nắm kéo khung Inspector lướt vào đường ray hàng tab giữa Focus và Bookmarks
- **THEN** Inspector gộp ngay về hàng tab ở giữa Focus và Bookmarks, và Bottom View không còn cột Right

#### Scenario: Đổi chỗ cột Tab duy nhất với cột bên mà không mất hàng tab
- **WHEN** hàng tab chỉ còn Focus và Inspector đang ở Right (`[Focus] | [Inspector]`), người dùng nắm kéo khung Focus sang phải vượt qua tâm cột Inspector
- **THEN** Inspector chuyển sang Left để trên màn hình thành `[Inspector] | [Focus]`, và Focus vẫn ở chỗ đặt Tab để người dùng có thể kéo Inspector gộp lại vào hàng tab sau đó

#### Scenario: Nhấn Esc hoàn tác khi đang kéo
- **WHEN** người dùng nắm kéo Inspector từ hàng tab tách sang Right (bố cục đã chia đôi live) rồi nhấn `Esc` trước khi thả chuột
- **THEN** Inspector trở về ngay vị trí cũ trên hàng tab như trước lúc bắt đầu kéo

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

