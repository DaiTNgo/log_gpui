## MODIFIED Requirements

### Requirement: Cột của Bottom View
Bottom View SHALL là một dãy từ một đến năm cột ngang nhau, xếp từ trái sang phải. Mỗi cột SHALL có hàng tab riêng chứa một hoặc nhiều nhóm (Focus Tabs, Bookmarks, Terminal, Inspector, OpenTelemetry), và SHALL hiện bên dưới tab đang mở của nhóm đang mở trong cột đó. Mỗi nhóm SHALL ở đúng một cột, hoặc ở một cửa sổ riêng của hệ điều hành (Window). Hệ thống SHALL NOT có chỗ đặt nổi trên cửa sổ, và SHALL NOT có cột nào đặc biệt hơn cột khác. Một cột không còn nhóm nào SHALL biến mất. Khi có từ hai cột trở lên, mỗi cột SHALL là một island riêng. Mỗi cột trừ cột cuối SHALL có độ rộng riêng đổi được bằng splitter ở mép phải; cột cuối lấp phần còn lại; không cột nào hẹp hơn mức cần nhất của các nhóm trong nó. Khi một cột mới được tạo, mọi cột SHALL chia đều độ rộng. Cột của mỗi nhóm, thứ tự các nhóm trong cột, nhóm đang mở và độ rộng của mỗi cột SHALL được nhớ cho toàn ứng dụng. Lệnh "Reset Panel Layout" SHALL đưa mọi nhóm về một cột theo thứ tự `Focus, Bookmarks, Terminal, Inspector, OpenTelemetry`. Cấu hình ghi theo cách cũ (Tab/Left/Right) SHALL được đọc thành cột: mỗi phần ở Left một cột riêng, đứng trước một cột chứa các phần ở Tab, rồi đến mỗi phần ở Right một cột riêng. Cấu hình do bản trước ghi, không có OpenTelemetry, SHALL được đọc như trước, với OpenTelemetry ở cuối cột thứ nhất.

#### Scenario: Mặc định một cột
- **WHEN** người dùng mở Bottom View lần đầu, hoặc sau "Reset Panel Layout"
- **THEN** có đúng một cột, hàng tab của nó có Focus Tab, Bookmarks và Inspector (cộng Terminal trên Log Space có Device, và OpenTelemetry trên Log Space có telemetry)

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
- **THEN** Bottom View có các cột `[Bookmarks] [Focus, Inspector, OpenTelemetry] [Terminal]`

#### Scenario: Cấu hình cột chưa có OpenTelemetry
- **WHEN** `bottom_view.tsv` do bản trước ghi có các cột `[Inspector] [Focus, Bookmarks, Terminal]` và thứ tự bốn nhóm
- **THEN** sau khi mở ứng dụng, các cột là `[Inspector, OpenTelemetry] [Focus, Bookmarks, Terminal]`: OpenTelemetry ở cuối cột thứ nhất
