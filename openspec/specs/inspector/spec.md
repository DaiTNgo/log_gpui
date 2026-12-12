# inspector Specification

## Purpose
Inspector: khung luôn hiện đủ text lưu trữ của dòng đang xem, kèm Continuation Line, là một phần của Bottom View: mặc định là một tab, có thể split, nổi hoặc mở trong cửa sổ riêng. Đây là chỗ duy nhất đọc một dòng đúng như trong file, trọn vẹn một lúc (thay cho Raw View, ADR-0018).
## Requirements
### Requirement: Inspector là một phần của Bottom View
Inspector SHALL là một phần của Bottom View, như Focus Tab, Bookmarks và Terminal: mặc định là một tab của Bottom View. `⌘I` và mục Inspector trong nút **+** của Bottom View SHALL mở tab đó (và mở Bottom View nếu đang thu gọn); nhấn `⌘I` khi tab đó đang hiện SHALL đóng nó. Inspector SHALL NOT nằm dưới Main View, SHALL NOT nằm trong dock phải, và status bar SHALL NOT có nút Inspector.

#### Scenario: Mở Inspector
- **WHEN** Bottom View đang thu gọn và người dùng nhấn `⌘I`
- **THEN** Bottom View mở ở tab Inspector, hiện dòng đang xem

#### Scenario: Mở form dài trong dock phải
- **WHEN** Inspector đang hiện một dòng và người dùng mở form New rule cùng một thẻ Filter có 30 giá trị
- **THEN** Inspector không đổi chỗ, không đổi chiều cao

### Requirement: Chỗ đặt Inspector
Inspector SHALL ở đúng một trong các chỗ, như mọi phần của Bottom View: tab trong Bottom View, Left hoặc Right trong Bottom View, hoặc mở trong cửa sổ riêng. Inspector SHALL NOT nổi trên cửa sổ. Chỗ đặt SHALL chọn được từ menu chuột phải trên tab, từ icon chỗ đặt ở header (có dấu ở chỗ đang dùng), hoặc bằng cách kéo tay nắm ⋮⋮: thả lên vùng tab, vùng Left hay vùng Right của Bottom View SHALL đặt ở đó, thả ra ngoài SHALL để Inspector ở chỗ cũ. Chỗ đã chọn SHALL được nhớ cho toàn ứng dụng.
- Left hoặc Right: Inspector cao bằng Bottom View và tab đang chọn nằm ở bên còn lại; Inspector SHALL không còn trong hàng tab.
- Cửa sổ riêng: Inspector mở trong một cửa sổ của hệ điều hành và vẫn theo dòng đang xem; hàng tab của Bottom View SHALL có một chip "Inspector · own window", bấm vào SHALL đưa Inspector về thành tab.

#### Scenario: Split cạnh Bookmarks
- **WHEN** Bottom View đang ở Bookmarks và người dùng chuột phải tab Inspector rồi chọn "Right"
- **THEN** Bookmarks ở bên trái, Inspector ở bên phải trong Bottom View, và tab Inspector biến khỏi hàng tab

#### Scenario: Inspector bên trái
- **WHEN** Bottom View đang ở Focus Tab và người dùng chọn "Left" cho Inspector
- **THEN** Inspector ở bên trái, Focus Tab ở bên phải

#### Scenario: Thả ra ngoài
- **WHEN** người dùng kéo Inspector rồi thả giữa Main View, ngoài mọi vùng sáng
- **THEN** Inspector ở lại chỗ cũ

#### Scenario: Đưa về từ cửa sổ riêng
- **WHEN** Inspector đang ở cửa sổ riêng và người dùng bấm chip "Inspector · own window"
- **THEN** cửa sổ đó đóng và Inspector là tab đang mở của Bottom View

### Requirement: Inspector luôn hiện đủ text
Inspector SHALL hiện text lưu trữ của dòng đang xem, kèm mọi Continuation Line của nó, đúng từng ký tự, mỗi dòng có số dòng. Khi khối có từ hai dòng, hàng của dòng hiện tại SHALL được tô nền để phân biệt với các dòng khác của khối. Dòng dài SHALL xuống dòng trong Inspector và SHALL NOT bị cắt. Header SHALL ghi Source File và số dòng. Inspector SHALL NOT có nút Copy: người dùng chọn text trong Inspector rồi chép như mọi chỗ khác. Inspector SHALL tô Syntax Color, Marker, Text Highlight và Match như view. Khi công tắc Pretty bật, cách trình bày đoạn JSON của một dòng SHALL theo requirement "Công tắc Pretty"; mọi ký tự của text lưu trữ SHALL vẫn hiện đủ và theo đúng thứ tự.

#### Scenario: Dòng có stack trace
- **WHEN** dòng đang xem có 4 dòng stack trace
- **THEN** Inspector hiện dòng đó và 4 dòng stack trace, đúng như trong file, không dòng nào bị cắt

#### Scenario: Chép bằng vùng chọn
- **WHEN** người dùng chọn hết text trong Inspector rồi nhấn ⌘C
- **THEN** clipboard chứa dòng đó và các Continuation Line của nó, đúng như trong file

#### Scenario: Bấm một dòng giữa stack trace
- **WHEN** dòng 312 có ba Continuation Line 313 đến 315 và người dùng bấm dòng 314
- **THEN** Inspector hiện dòng 312 đến 315, và hàng của dòng 314 được tô nền

#### Scenario: Khối một dòng
- **WHEN** dòng đang xem không có Continuation Line
- **THEN** Inspector hiện dòng đó, không tô nền

### Requirement: Inspector đi theo dòng đang xem
Bấm lên chữ của một dòng trong view hay Bottom View SHALL đổi dòng Inspector hiện, và SHALL NOT bỏ các dòng đang chọn ở Gutter. Bấm lên một Continuation Line SHALL hiện Parent Line của nó. Đi sang dòng khác dùng phím ↑↓ của view; Inspector SHALL NOT có nút riêng cho việc đó.

#### Scenario: Bấm dòng khác
- **WHEN** dòng 9 đến 11 đang chọn ở Gutter và người dùng bấm lên chữ của dòng 20
- **THEN** Inspector hiện dòng 20 và dòng 9 đến 11 vẫn đang chọn

### Requirement: Công tắc Pretty
Header của Inspector SHALL có công tắc "Pretty", mặc định tắt, trạng thái được nhớ cho toàn ứng dụng. Khi bật, với mỗi dòng của khối có một đoạn là JSON object hoặc array hợp lệ và khác rỗng, Inspector SHALL trình bày đoạn đầu tiên như vậy thụt lề, mỗi khoá hoặc phần tử một hàng, và giữ nguyên phần trước và sau đoạn đó. Việc trình bày SHALL chỉ chèn xuống dòng và thụt lề: thứ tự khoá, số, chuỗi và escape SHALL giữ nguyên như text lưu trữ. Dòng không có đoạn JSON hợp lệ SHALL hiện như khi Pretty tắt. Chọn hết rồi chép SHALL cho đúng text lưu trữ dù Pretty bật hay tắt; chép một vùng chọn trong phần đã trình bày SHALL cho đoạn tương ứng của text lưu trữ, không có xuống dòng hay thụt lề do Pretty chèn. Marker và Text Highlight SHALL được tô đúng chỗ trong phần đã trình bày. Hệ thống SHALL có Command "Inspector: Toggle Pretty" không gán sẵn Shortcut.

#### Scenario: Bật Pretty
- **WHEN** dòng đang xem là `10:00:12 INFO req {"user":42,"items":[{"id":1}]}` và người dùng bật Pretty
- **THEN** Inspector hiện `10:00:12 INFO req {` trên hàng đầu, rồi `"user":42`, `"items"` và các phần tử của nó mỗi thứ một hàng, thụt lề theo cấp

#### Scenario: Chép cả Inspector
- **WHEN** Pretty đang bật và người dùng chọn hết text trong Inspector rồi nhấn ⌘C
- **THEN** clipboard là `10:00:12 INFO req {"user":42,"items":[{"id":1}]}`, đúng như trong file

#### Scenario: Chép một phần
- **WHEN** Pretty đang bật và người dùng bôi từ `"user"` tới hết `"items"` trên hai hàng rồi nhấn ⌘C
- **THEN** clipboard là `"user":42,"items"`

#### Scenario: Không có JSON
- **WHEN** Pretty đang bật và dòng đang xem là `connection timeout {user}`
- **THEN** Inspector hiện dòng đó như khi Pretty tắt

#### Scenario: Giữ nguyên nội dung
- **WHEN** đoạn JSON trong file là `{"b":1.50,"a":"xA"}` và Pretty bật
- **THEN** Inspector hiện khoá `b` trước khoá `a`, số ghi `1.50`, và chuỗi ghi `xA`

#### Scenario: Nhớ trạng thái
- **WHEN** người dùng bật Pretty, thoát app rồi mở lại
- **THEN** Pretty vẫn bật

#### Scenario: Marker trong JSON
- **WHEN** dòng có Marker trên `42` trong `"user":42` và Pretty bật
- **THEN** `42` được tô màu Marker trên hàng `"user":42`

