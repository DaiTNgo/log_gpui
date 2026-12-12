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
Inspector SHALL ở đúng một trong bốn chỗ, như mọi phần của Bottom View: tab trong Bottom View, split bên phải trong Bottom View, nổi trên cửa sổ, hoặc mở trong cửa sổ riêng. Chỗ đặt SHALL chọn được từ menu chuột phải trên tab, từ nút bố cục ở header Inspector (có dấu ở chỗ đang dùng), hoặc bằng cách kéo tay nắm ⋮⋮: thả lên vùng tab hay vùng split của Bottom View SHALL đặt ở đó, thả ra ngoài SHALL cho nổi tại chỗ thả. Chỗ đã chọn SHALL được nhớ cho toàn ứng dụng.
- Split bên phải: Inspector cao bằng Bottom View và tab đang chọn nằm bên trái; Inspector SHALL không còn trong hàng tab.
- Nổi: Inspector là một khung nổi trên cửa sổ, kéo header để dời, kéo góc để đổi cỡ.
- Cửa sổ riêng: Inspector mở trong một cửa sổ của hệ điều hành và vẫn theo dòng đang xem; hàng tab của Bottom View SHALL có một chip "Inspector · own window", bấm vào SHALL đưa Inspector về thành tab.

#### Scenario: Split cạnh Bookmarks
- **WHEN** Bottom View đang ở Bookmarks và người dùng chuột phải tab Inspector rồi chọn "Split right"
- **THEN** Bookmarks ở bên trái, Inspector ở bên phải trong Bottom View, và tab Inspector biến khỏi hàng tab

#### Scenario: Thả ra ngoài
- **WHEN** người dùng kéo Inspector rồi thả giữa Main View, ngoài mọi vùng sáng
- **THEN** Inspector nổi tại chỗ thả

#### Scenario: Đưa về từ cửa sổ riêng
- **WHEN** Inspector đang ở cửa sổ riêng và người dùng bấm chip "Inspector · own window"
- **THEN** cửa sổ đó đóng và Inspector là tab đang mở của Bottom View

### Requirement: Inspector luôn hiện đủ text
Inspector SHALL hiện text lưu trữ của dòng đang xem, kèm mọi Continuation Line của nó, đúng từng ký tự, mỗi dòng có số dòng. Dòng dài SHALL xuống dòng trong Inspector và SHALL NOT bị cắt. Header SHALL ghi Source File và số dòng. Inspector SHALL NOT có nút Copy: người dùng chọn text trong Inspector rồi chép như mọi chỗ khác. Inspector SHALL tô Syntax Color, Marker, Text Highlight và Match như view.

#### Scenario: Dòng có stack trace
- **WHEN** dòng đang xem có 4 dòng stack trace
- **THEN** Inspector hiện dòng đó và 4 dòng stack trace, đúng như trong file, không dòng nào bị cắt

#### Scenario: Chép bằng vùng chọn
- **WHEN** người dùng chọn hết text trong Inspector rồi nhấn ⌘C
- **THEN** clipboard chứa dòng đó và các Continuation Line của nó, đúng như trong file

### Requirement: Inspector đi theo dòng đang xem
Bấm lên chữ của một dòng trong view hay Bottom View SHALL đổi dòng Inspector hiện, và SHALL NOT bỏ các dòng đang chọn ở Gutter. Bấm lên một Continuation Line SHALL hiện Parent Line của nó. Đi sang dòng khác dùng phím ↑↓ của view; Inspector SHALL NOT có nút riêng cho việc đó.

#### Scenario: Bấm dòng khác
- **WHEN** dòng 9 đến 11 đang chọn ở Gutter và người dùng bấm lên chữ của dòng 20
- **THEN** Inspector hiện dòng 20 và dòng 9 đến 11 vẫn đang chọn
