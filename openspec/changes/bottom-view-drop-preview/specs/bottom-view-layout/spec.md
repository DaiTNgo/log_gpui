## MODIFIED Requirements

### Requirement: Kéo thả một phần
Kéo trên icon chỗ đặt (`{id}-place`) của khung nhóm đang hoạt động (cả trong hàng tab lẫn ở cột Left/Right) SHALL đưa cả nhóm đó vào chế độ kéo mà không mở menu chỗ đặt và không cần tay nắm `⋮⋮` rời. Bấm thả nhanh trên icon chỗ đặt SHALL vẫn mở menu chỗ đặt như bình thường. Nhấn giữ hay kéo trên các tab, nút `+` hay các nút hành động khác của nhóm SHALL NOT kích hoạt kéo nhóm.

Trong suốt khi ở chế độ kéo, Bottom View SHALL hiển thị nhãn tên nhóm đi theo con trỏ và SHALL báo trước chỗ nhóm sẽ rơi nếu thả tại vị trí hiện tại, nhưng SHALL NOT đổi chỗ đặt, thứ tự hay độ rộng thật của bất kỳ nhóm nào trước khi thả:
- Khi nhóm Tab được kéo dọc đường ray hàng tab và con trỏ vượt qua tâm (50% độ rộng) của một khung nhóm khác trên hàng tab, các khung nhóm SHALL trượt ngay sang vị trí sẽ có sau khi đổi thứ tự (khung đang kéo vào chỗ đích, các khung bị vượt qua dịch sang nhường chỗ), không có lớp phủ.
- Khi con trỏ ở một vùng mà thả xuống sẽ đổi bố cục (tách sang Left/Right, gộp về hàng tab, đổi chỗ hai cột bên, chuyển cột bên sang vế đối diện quanh nhóm Tab duy nhất), Bottom View SHALL hiển thị một lớp phủ viền màu accent trùm đúng vùng nhóm sẽ chiếm, kèm nhãn "Move here". Lớp phủ SHALL chỉ hiện theo con trỏ trong lúc kéo, SHALL đổi ngay khi con trỏ sang vùng khác và SHALL tắt khi con trỏ ở chỗ thả xuống không đổi gì hoặc rời Bottom View.

Các vùng thả trong Bottom View:
- Thả trên đường ray hàng tab SHALL đổi thứ tự nhóm trong `order` đúng như các khung đang trượt báo trước.
- Khi nhóm đang kéo ở Tab (và hàng tab còn ít nhất một nhóm có mặt khác) được thả ở dải mép Trái / Phải của cột hàng tab hoặc ngoài cột đó về phía Trái / Phải, nhóm đó SHALL tách thành cột Left / Right và các cột chia lại độ rộng. Thả ở phần giữa thân cột hàng tab (ngoài hai dải mép) SHALL NOT đổi bố cục.
- Khi nhóm Tab được thả trên thanh tab của một cột ở Left hay Right, cột đó SHALL gộp về hàng tab cạnh nhóm đang kéo.
- Khi thả một cột qua tâm (50% độ rộng) của một cột bên khác, hai cột SHALL đổi chỗ. Khi nhóm đang kéo là nhóm duy nhất có mặt trong Tab và được thả qua tâm một cột ở Left hay Right, cột bên đó SHALL chuyển sang vế đối diện để hai cột đổi chỗ trên màn hình mà nhóm đang kéo vẫn giữ chỗ đặt Tab (luôn duy trì cột hàng tab làm điểm neo).
- Khi thả một cột ở Left hay Right vào đường ray hàng tab (hoặc qua vùng đệm vào thân cột Tab), nhóm đó SHALL gộp về lại thành khung nhóm trên hàng tab tại vị trí tương ứng.

Thả chuột SHALL chốt đúng bố cục mà lớp phủ hoặc các khung đang trượt báo trước, và lưu xuống cấu hình. Thả ở chỗ không có báo trước SHALL giữ nguyên bố cục. Nhấn `Esc` (hoặc khi hệ thống hủy thao tác chạm) trong lúc đang kéo SHALL tắt lớp phủ, trả các khung trên hàng tab về chỗ cũ và giữ nguyên bố cục như trước lúc bắt đầu kéo.

#### Scenario: Chỉ icon chỗ đặt mới kích hoạt kéo nhóm
- **WHEN** người dùng kéo trên tab "Bookmarks" hay nút `+` tạo danh sách mới
- **THEN** nhóm Bookmarks không vào chế độ kéo và không đổi vị trí; còn khi kéo trên icon chỗ đặt của nhóm Bookmarks thì nhóm vào chế độ kéo và không mở menu chỗ đặt khi nhả chuột

#### Scenario: Các khung trượt báo trước thứ tự mới trên hàng tab
- **WHEN** hàng tab đang có `[Focus] [Bookmarks] [Inspector]` và người dùng kéo icon chỗ đặt của Bookmarks sang trái vượt qua tâm khung Focus (chưa thả chuột)
- **THEN** khung Bookmarks hiện ở chỗ của Focus và khung Focus trượt sang phải, nhưng `order` vẫn là `[Focus, Bookmarks, Inspector]`; sau khi thả, `order` thành `[Bookmarks, Focus, Inspector]` và các khung đứng đúng chỗ đó

#### Scenario: Lớp phủ báo trước tách sang Right
- **WHEN** mọi nhóm đang ở hàng tab và người dùng kéo icon chỗ đặt của Inspector tới dải mép phải của Bottom View (đang giữ chuột)
- **THEN** một lớp phủ viền accent kèm "Move here" trùm nửa phải của cột hàng tab trong khi Inspector vẫn ở hàng tab; sau khi thả, Inspector tách thành island ở Right và chia sẻ độ rộng với cột hàng tab

#### Scenario: Giữa thân cột hàng tab không đổi gì
- **WHEN** hàng tab có `[Focus] [Bookmarks] [Inspector]` và người dùng kéo icon chỗ đặt của Inspector vào giữa thân cột hàng tab rồi thả
- **THEN** không có lớp phủ trong lúc con trỏ ở đó, và sau khi thả bố cục, thứ tự cùng độ rộng giữ nguyên như trước

#### Scenario: Gộp cột bên về lại hàng tab
- **WHEN** Inspector đang ở Right và người dùng kéo icon chỗ đặt của Inspector lướt vào đường ray hàng tab giữa Focus và Bookmarks
- **THEN** trong lúc kéo, cột Right vẫn còn; sau khi thả, Inspector gộp về hàng tab ở giữa Focus và Bookmarks, và Bottom View không còn cột Right

#### Scenario: Đổi chỗ cột Tab duy nhất với cột bên mà không mất hàng tab
- **WHEN** hàng tab chỉ còn Focus và Inspector đang ở Right (`[Focus] | [Inspector]`), người dùng kéo icon chỗ đặt của Focus sang phải vượt qua tâm cột Inspector
- **THEN** lớp phủ trùm vùng Focus sẽ chiếm; sau khi thả, Inspector chuyển sang Left để trên màn hình thành `[Inspector] | [Focus]`, và Focus vẫn ở chỗ đặt Tab để người dùng có thể kéo Inspector gộp lại vào hàng tab sau đó

#### Scenario: Nhấn Esc hủy khi đang kéo
- **WHEN** người dùng kéo icon chỗ đặt của Inspector từ hàng tab tới dải mép phải (lớp phủ đang hiện) rồi nhấn `Esc` trước khi thả chuột
- **THEN** lớp phủ tắt, cú kéo kết thúc, và Inspector vẫn ở chỗ cũ trên hàng tab, bố cục không đổi

#### Scenario: Cú kéo không bị ngắt khi báo trước
- **WHEN** người dùng kéo một nhóm lần lượt qua đường ray hàng tab, dải mép trái, giữa thân và dải mép phải mà không nhả chuột
- **THEN** cú kéo vẫn tiếp tục suốt quá trình (nhãn tên nhóm vẫn theo con trỏ), và khi thả ở dải mép phải thì bố cục đổi đúng như lớp phủ cuối cùng báo trước
