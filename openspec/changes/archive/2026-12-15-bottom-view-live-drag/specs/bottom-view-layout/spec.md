## MODIFIED Requirements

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
