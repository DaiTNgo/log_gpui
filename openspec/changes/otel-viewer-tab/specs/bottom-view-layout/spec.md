## MODIFIED Requirements

### Requirement: Ba chỗ đặt của một phần
Mỗi phần của Bottom View (Focus Tab, Bookmarks, Terminal, Inspector, OpenTelemetry) SHALL ở đúng một trong các chỗ: Tab (trong hàng tab của Bottom View), Left hoặc Right (cột bên trái hoặc bên phải của Bottom View, cao bằng Bottom View), hoặc Window (một cửa sổ riêng của hệ điều hành). Hệ thống SHALL NOT có chỗ đặt nổi trên cửa sổ. Bất kỳ số phần nào cũng có thể ở Left hoặc Right cùng lúc, xếp cạnh nhau từ trái sang phải theo thứ tự chung (`order`) của Bottom View. Phần ở Left hay Right SHALL NOT còn trong hàng tab. Chỗ đặt của mỗi phần và thứ tự chung (`order`) của năm phần SHALL được nhớ cho toàn ứng dụng; lệnh "Reset Panel Layout" SHALL đưa mọi phần về Tab theo thứ tự mặc định `Focus, Bookmarks, Terminal, Inspector, OpenTelemetry`. Bố cục đã lưu bởi bản cũ chỉ có bốn phần SHALL được đọc như trước, với OpenTelemetry thêm vào cuối `order` và ở Tab.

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
- **WHEN** người dùng sắp thứ tự `Bookmarks, Focus, Inspector, Terminal, OpenTelemetry`, đặt Bookmarks ở Left, thoát rồi mở lại ứng dụng
- **THEN** Bookmarks vẫn ở Left và thứ tự các nhóm được giữ nguyên như trước khi thoát

#### Scenario: Bố cục cũ bốn phần
- **WHEN** `bottom_view.tsv` do bản cũ ghi có thứ tự `Inspector, Focus, Bookmarks, Terminal` và Inspector ở Right
- **THEN** sau khi mở ứng dụng, thứ tự là `Inspector, Focus, Bookmarks, Terminal, OpenTelemetry`, Inspector vẫn ở Right, và OpenTelemetry ở Tab
