# bottom-view-layout Specification

## Purpose
TBD - created by archiving change bottom-view-placement. Update Purpose after archive.
## Requirements
### Requirement: Icon và menu chỗ đặt
Nhóm đang mở của mỗi cột SHALL có đúng một icon chỗ đặt trong khung của nó trên hàng tab. Bấm icon SHALL mở menu gồm "Split Left", "Split Right", "Move to ▸" (mỗi cột khác một mục, gọi theo tên các nhóm trong cột đó) và "Open in new window". "Split Left" và "Split Right" SHALL đưa nhóm vào một cột mới ngay bên trái hoặc bên phải cột hiện tại của nó, và SHALL mờ đi khi nhóm đứng một mình trong cột. "Move to ▸" SHALL không có khi chỉ có một cột. Bấm icon SHALL NOT tự đổi kích thước hay chỗ của nhóm. Kéo trên icon chỗ đặt SHALL NOT kéo nhóm. Menu chuột phải trên một tab của Bottom View SHALL có cùng các mục. Với nhóm có nhiều tab (Focus Tab, Bookmarks), menu SHALL tác động lên cả nhóm. Nhóm ở Window SHALL để lại một chip ở cuối hàng tab của cột thứ nhất; bấm chip SHALL đưa nhóm về cuối cột thứ nhất.

#### Scenario: Mở menu trong một cột
- **WHEN** chỉ có một cột, Inspector đang mở, người dùng bấm icon chỗ đặt
- **THEN** menu có "Split Left", "Split Right" và "Open in new window", không có "Move to ▸"

#### Scenario: Split Right
- **WHEN** chỉ có một cột `[Focus, Bookmarks, Inspector]`, người dùng chọn "Split Right" cho Inspector
- **THEN** Bottom View có hai cột `[Focus, Bookmarks] [Inspector]`

#### Scenario: Move to một cột khác
- **WHEN** các cột là `[Focus] [Bookmarks] [Inspector]`, người dùng chọn "Move to ▸ Bookmarks" cho Inspector
- **THEN** các cột là `[Focus] [Bookmarks, Inspector]`

#### Scenario: Split mờ khi đứng một mình
- **WHEN** Inspector đứng một mình trong cột thứ hai và người dùng mở menu chỗ đặt của nó
- **THEN** "Split Left" và "Split Right" mờ đi, "Move to ▸" có cột thứ nhất

#### Scenario: Open in new window
- **WHEN** người dùng chọn "Open in new window" cho Terminal
- **THEN** Terminal mở trong một cửa sổ riêng, và hàng tab của cột thứ nhất có chip để đưa nó về

#### Scenario: Bấm icon không đổi gì
- **WHEN** người dùng bấm icon chỗ đặt rồi nhấn Esc
- **THEN** kích thước và chỗ của mọi nhóm như trước

#### Scenario: Icon chỗ đặt không kéo
- **WHEN** người dùng nhấn trên icon chỗ đặt của Inspector rồi kéo tới dải mép phải và thả
- **THEN** không có proxy, không có lớp phủ, và bố cục giữ nguyên

### Requirement: Kéo thả một phần
Mỗi tab của một nhóm trên hàng tab của một cột (từng Focus Tab, từng danh sách Bookmarks, tab Terminal, tab Inspector) SHALL là tay nắm kéo của cả nhóm đó. Bấm thả nhanh trên tab SHALL vẫn mở tab đó; chuột phải SHALL vẫn mở menu; nhấp đúp SHALL vẫn đổi tên như bình thường. Kéo trên nút × của tab, nút `+` hay các nút hành động khác của nhóm SHALL NOT kéo nhóm. Với chuột và trackpad, nhấn rồi di chuyển SHALL bắt đầu kéo ngay, không cần giữ trước.

Nhấn giữ một tab khoảng 350ms mà chưa di chuyển SHALL cầm nhóm lên: Bottom View SHALL hiện ngay nhãn tên nhóm (proxy) với góc trên trái tại con trỏ, SHALL làm mờ các tab của nhóm, và SHALL hiện mờ hai dải mép (viền đứt, không nhãn) của mọi cột. Khi con trỏ bắt đầu di chuyển, nhãn SHALL tiếp tục đi theo con trỏ mà không nhảy chỗ. Nhả chuột khi chưa di chuyển SHALL tắt nhãn và các dải mép, SHALL NOT mở tab và SHALL NOT đổi bố cục.

Trong suốt khi cầm hoặc kéo, con trỏ trên Bottom View SHALL có dạng bàn tay nắm, các dải mép mờ SHALL vẫn hiện, Bottom View SHALL hiển thị nhãn tên nhóm đi theo con trỏ, và SHALL báo trước chỗ nhóm sẽ rơi nếu thả tại vị trí hiện tại. Bottom View SHALL NOT đổi cột, thứ tự hay độ rộng thật của bất kỳ nhóm nào trước khi thả. Các vùng thả:
- Trên hàng tab của cột đang chứa nhóm: khi con trỏ vượt qua tâm (50% độ rộng) của một khung nhóm khác, các khung SHALL trượt ngay sang vị trí sẽ có sau khi đổi thứ tự, không có lớp phủ; thả SHALL đổi thứ tự như thế.
- Trên hàng tab của một cột khác: Bottom View SHALL hiển thị lớp phủ viền accent trùm cột đó (không có nhãn chữ, không vẽ dải mép nét đứt), cùng một vạch chèn trên hàng tab ở chỗ nhóm sẽ vào (trước khung đầu tiên có tâm nằm bên phải con trỏ). Thả SHALL đưa nhóm vào cột đó ở chỗ ấy.
- Ở dải mép trái hoặc phải trong thân của bất kỳ cột nào: Bottom View SHALL hiển thị lớp phủ trùm nửa cột phía đó với nhãn "Split left" hoặc "Split right", vẽ đè lên dải mờ. Thả SHALL tạo một cột mới chứa nhóm, ngay bên trái hoặc bên phải cột đó, và các cột SHALL chia lại độ rộng.
- Ở phần giữa thân cột, hoặc khi thả xuống không đổi gì (ví dụ nhóm đứng một mình được thả vào mép giáp với chính cột của nó): SHALL NOT có lớp phủ, và thả SHALL NOT đổi bố cục.

Lớp phủ SHALL chỉ hiện theo con trỏ trong lúc kéo, SHALL đổi ngay khi con trỏ sang vùng khác, và SHALL tắt khi con trỏ rời Bottom View. Thả chuột SHALL chốt đúng điều đang được báo trước và lưu xuống cấu hình. Nhấn `Esc` (hoặc khi hệ thống hủy thao tác chạm) trong lúc đang cầm hoặc kéo SHALL tắt nhãn, lớp phủ và các dải mép, trả các khung về chỗ cũ, và giữ nguyên bố cục như trước lúc bắt đầu.

#### Scenario: Kéo trên tab dời cả nhóm
- **WHEN** chỉ có một cột `[Focus, Bookmarks, Inspector]` với hai Focus Tab, người dùng kéo tab "Focus 2" tới dải mép phải rồi thả
- **THEN** các cột là `[Bookmarks, Inspector] [Focus]`, và cả hai Focus Tab ở cột mới

#### Scenario: Bấm nhanh trên tab vẫn mở tab
- **WHEN** Inspector đang mở, người dùng bấm nhanh tab "Bookmarks" mà không di chuyển
- **THEN** Bookmarks mở, không có proxy, không có lớp phủ, bố cục không đổi

#### Scenario: Nút × không kéo
- **WHEN** người dùng nhấn trên nút × của một Focus Tab rồi kéo tới dải mép phải và thả
- **THEN** không có lớp phủ, Focus Tab không bị đóng, và bố cục giữ nguyên

#### Scenario: Long press hiện proxy ngay
- **WHEN** người dùng nhấn giữ tab "Inspector" khoảng 350ms mà không di chuyển
- **THEN** nhãn "Inspector" hiện tại con trỏ, tab Inspector mờ đi, hai dải mép của mọi cột hiện mờ, và bố cục chưa đổi

#### Scenario: Long press rồi nhả không đổi gì
- **WHEN** người dùng nhấn giữ tab "Bookmarks" cho tới khi nhãn hiện, rồi nhả chuột mà không di chuyển
- **THEN** nhãn và các dải mép tắt, tab Bookmarks không mở, và bố cục giữ nguyên

#### Scenario: Các khung trượt báo trước thứ tự mới trong cột
- **WHEN** một cột có `[Focus] [Bookmarks] [Inspector]` và người dùng kéo tab "Bookmarks" sang trái vượt qua tâm khung Focus (chưa thả chuột)
- **THEN** khung Bookmarks hiện ở chỗ của Focus, khung Focus trượt sang phải, và thứ tự lưu chưa đổi; sau khi thả, thứ tự thành `[Bookmarks] [Focus] [Inspector]`

#### Scenario: Tách thành cột mới ở mép phải
- **WHEN** chỉ có một cột `[Focus, Bookmarks, Inspector]`, người dùng kéo tab "Inspector" tới dải mép phải trong thân (đang giữ chuột)
- **THEN** lớp phủ "Split right" trùm nửa phải của cột trong khi Inspector vẫn ở cột cũ; sau khi thả, các cột là `[Focus, Bookmarks] [Inspector]` với độ rộng chia đều

#### Scenario: Thả vào hàng tab của cột khác thì nằm ở cột đó
- **WHEN** các cột là `[Focus] [Bookmarks, Inspector]`, người dùng kéo tab "Bookmarks" lên hàng tab của cột thứ nhất, bên phải khung Focus
- **THEN** lớp phủ viền accent (không nhãn) trùm cột thứ nhất và có vạch chèn sau khung Focus; sau khi thả, các cột là `[Focus, Bookmarks] [Inspector]`

#### Scenario: Tách cạnh một cột ở giữa
- **WHEN** các cột là `[Focus] [Bookmarks] [Inspector]` và người dùng thả Focus ở dải mép phải của cột Bookmarks
- **THEN** các cột là `[Bookmarks] [Focus] [Inspector]`

#### Scenario: Giữa thân cột không đổi gì
- **WHEN** người dùng kéo tab "Inspector" vào giữa thân một cột rồi thả
- **THEN** không có lớp phủ trong lúc con trỏ ở đó (chỉ có các dải mép mờ), và sau khi thả bố cục giữ nguyên

#### Scenario: Nhấn Esc hủy khi đang kéo
- **WHEN** người dùng kéo tab "Inspector" tới dải mép phải (lớp phủ đang hiện) rồi nhấn `Esc` trước khi thả chuột
- **THEN** nhãn, lớp phủ và các dải mép tắt, cú kéo kết thúc, và Inspector vẫn ở cột cũ, bố cục không đổi

#### Scenario: Cú kéo không bị ngắt khi báo trước
- **WHEN** người dùng kéo tab của một nhóm lần lượt qua hàng tab, dải mép trái, giữa thân và dải mép phải mà không nhả chuột
- **THEN** cú kéo vẫn tiếp tục suốt quá trình (nhãn tên nhóm vẫn theo con trỏ), và khi thả thì bố cục đổi đúng như lớp phủ cuối cùng báo trước

### Requirement: Lệnh dời Inspector và Terminal
Command Palette và trang Keymap SHALL có, cho Inspector và cho Terminal, các lệnh: Split Left, Split Right, Move to the First Column và Move to a New Window. Hệ thống SHALL NOT có lệnh dời tới Floating. Shortcut người dùng đã gán cho lệnh "Split Right" hay "Move … to the Right" trước đây SHALL áp dụng cho lệnh Split Right; lệnh "to the Left" cũ ứng với Split Left; lệnh "to a Tab" cũ ứng với Move to the First Column.

#### Scenario: Danh sách lệnh
- **WHEN** người dùng mở Command Palette và gõ "inspector"
- **THEN** danh sách có Split Left, Split Right, Move to the First Column và Move to a New Window cho Inspector

#### Scenario: Shortcut cũ vẫn chạy
- **WHEN** người dùng đã gán một shortcut cho "Move Inspector to the Right" ở bản trước, rồi nhấn shortcut đó khi chỉ có một cột
- **THEN** Inspector tách thành cột mới bên phải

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

### Requirement: Cột của Bottom View
Bottom View SHALL là một dãy từ một đến bốn cột ngang nhau, xếp từ trái sang phải. Mỗi cột SHALL có hàng tab riêng chứa một hoặc nhiều nhóm (Focus Tabs, Bookmarks, Terminal, Inspector), và SHALL hiện bên dưới tab đang mở của nhóm đang mở trong cột đó. Mỗi nhóm SHALL ở đúng một cột, hoặc ở một cửa sổ riêng của hệ điều hành (Window). Hệ thống SHALL NOT có chỗ đặt nổi trên cửa sổ, và SHALL NOT có cột nào đặc biệt hơn cột khác. Một cột không còn nhóm nào SHALL biến mất. Khi có từ hai cột trở lên, mỗi cột SHALL là một island riêng. Mỗi cột trừ cột cuối SHALL có độ rộng riêng đổi được bằng splitter ở mép phải; cột cuối lấp phần còn lại; không cột nào hẹp hơn mức cần nhất của các nhóm trong nó. Khi một cột mới được tạo, mọi cột SHALL chia đều độ rộng. Cột của mỗi nhóm, thứ tự các nhóm trong cột, nhóm đang mở và độ rộng của mỗi cột SHALL được nhớ cho toàn ứng dụng. Lệnh "Reset Panel Layout" SHALL đưa mọi nhóm về một cột theo thứ tự `Focus, Bookmarks, Terminal, Inspector`. Cấu hình ghi theo cách cũ (Tab/Left/Right) SHALL được đọc thành cột: mỗi phần ở Left một cột riêng, đứng trước một cột chứa các phần ở Tab, rồi đến mỗi phần ở Right một cột riêng.

#### Scenario: Mặc định một cột
- **WHEN** người dùng mở Bottom View lần đầu, hoặc sau "Reset Panel Layout"
- **THEN** có đúng một cột, hàng tab của nó có Focus Tab, Bookmarks và Inspector (cộng Terminal trên Log Space có Device)

#### Scenario: Hai cột, mỗi cột nhiều nhóm
- **WHEN** Inspector và Bookmarks ở cột thứ hai, Focus ở cột thứ nhất
- **THEN** cột thứ nhất có hàng tab với Focus Tab; cột thứ hai có hàng tab với Bookmarks và Inspector, và hiện nhóm đang mở của nó

#### Scenario: Cột rỗng biến mất
- **WHEN** Focus ở cột thứ nhất, Inspector ở cột thứ hai, và người dùng chuyển Inspector vào cột thứ nhất
- **THEN** Bottom View chỉ còn một cột chứa Focus Tab và Inspector

#### Scenario: Không có chỗ nổi
- **WHEN** người dùng mở menu chỗ đặt của bất kỳ nhóm nào
- **THEN** menu không có "Float" hay "Floating"

#### Scenario: Đã lưu qua lần mở lại
- **WHEN** người dùng xếp `[Focus] [Bookmarks, Inspector]` với Inspector đang mở ở cột thứ hai, thoát rồi mở lại ứng dụng
- **THEN** Bottom View vẫn có hai cột như thế và Inspector vẫn là nhóm đang mở của cột thứ hai

#### Scenario: Đọc cấu hình cũ
- **WHEN** cấu hình cũ có Bookmarks ở Left, Focus và Inspector ở Tab, Terminal ở Right
- **THEN** Bottom View có các cột `[Bookmarks] [Focus, Inspector] [Terminal]`

