# inspector Specification

## Purpose
Inspector: khung luôn hiện đủ text lưu trữ của dòng đang xem, kèm Continuation Line, mặc định là dải ngang dưới view và di chuyển được tới chỗ khác hoặc nổi. Đây là chỗ duy nhất đọc một dòng đúng như trong file, trọn vẹn một lúc (thay cho Raw View, ADR-0018).
## Requirements
### Requirement: Inspector mặc định là dải dưới view
Mặc định Inspector SHALL nằm ngay dưới view, trên Focus Pane, trải hết chiều ngang của view. Ở chỗ này Inspector SHALL cao vừa đủ nội dung, tối đa 40% chiều cao vùng log; phần dư SHALL cuộn trong Inspector. `⌘I` và nút Inspector ở góc phải status bar, cạnh nút context sidebar, SHALL ẩn và hiện Inspector; trạng thái này SHALL được nhớ.

#### Scenario: Mở form dài trong sidebar
- **WHEN** Inspector đang hiện một dòng và người dùng mở form New rule cùng một thẻ Filter có 30 giá trị
- **THEN** Inspector không đổi chỗ, không đổi chiều cao

#### Scenario: Ẩn Inspector
- **WHEN** người dùng nhấn `⌘I` rồi khởi động lại ứng dụng
- **THEN** Inspector vẫn ẩn và view dùng chỗ của nó

### Requirement: Di chuyển Inspector
Inspector SHALL đặt được ở đúng một trong bốn chỗ: dưới view, bên phải Focus Pane, dưới context sidebar, hoặc nổi. Kéo tay nắm ⋮⋮ ở header SHALL làm các chỗ đặt được sáng lên; thả lên một chỗ SHALL đặt Inspector ở đó, thả ra ngoài SHALL cho Inspector nổi tại chỗ thả. Nút bố cục ở header SHALL mở menu chọn bốn chỗ đó, có dấu ở chỗ đang dùng, và mục "Hide Inspector". Chỗ đã chọn SHALL được nhớ cho toàn ứng dụng.
- Bên phải Focus Pane: Inspector cao bằng Focus Pane và SHALL chỉ hiện khi Focus Pane đang mở; chọn chỗ này SHALL mở Focus Pane.
- Dưới context sidebar: Inspector chiếm phần dưới cột sidebar; khi sidebar ẩn, Inspector SHALL giữ cột đó một mình.
- Nổi: Inspector là một khung nổi trên cửa sổ, kéo header để dời, kéo góc để đổi cỡ.

#### Scenario: Kéo sang cạnh Focus Pane
- **WHEN** Focus Pane đang mở ở Bookmarks Tab và người dùng kéo Inspector thả lên vùng sáng bên phải Focus Pane
- **THEN** Inspector nằm bên phải Focus Pane, cao bằng pane, và dải dưới view biến mất

#### Scenario: Thả ra ngoài
- **WHEN** người dùng kéo Inspector rồi thả giữa view, ngoài mọi vùng sáng
- **THEN** Inspector nổi tại chỗ thả, và view dùng lại phần chỗ dưới nó

#### Scenario: Chọn chỗ từ menu
- **WHEN** người dùng bấm nút bố cục ở header Inspector và chọn "Under the sidebar"
- **THEN** Inspector nằm dưới các section của context sidebar

### Requirement: Inspector luôn hiện đủ text
Inspector SHALL hiện text lưu trữ của dòng đang xem, kèm mọi Continuation Line của nó, đúng từng ký tự, mỗi dòng có số dòng. Dòng dài SHALL xuống dòng trong Inspector và SHALL NOT bị cắt. Header SHALL ghi Source File và số dòng. Inspector SHALL NOT có nút Copy: người dùng chọn text trong Inspector rồi chép như mọi chỗ khác. Inspector SHALL tô Syntax Color, Marker, Text Highlight và Match như view.

#### Scenario: Dòng có stack trace
- **WHEN** dòng đang xem có 4 dòng stack trace
- **THEN** Inspector hiện dòng đó và 4 dòng stack trace, đúng như trong file, không dòng nào bị cắt

#### Scenario: Chép bằng vùng chọn
- **WHEN** người dùng chọn hết text trong Inspector rồi nhấn ⌘C
- **THEN** clipboard chứa dòng đó và các Continuation Line của nó, đúng như trong file

### Requirement: Inspector đi theo dòng đang xem
Bấm lên chữ của một dòng trong view hay Focus Pane SHALL đổi dòng Inspector hiện, và SHALL NOT bỏ các dòng đang chọn ở Gutter. Bấm lên một Continuation Line SHALL hiện Parent Line của nó. Đi sang dòng khác dùng phím ↑↓ của view; Inspector SHALL NOT có nút riêng cho việc đó.

#### Scenario: Bấm dòng khác
- **WHEN** dòng 9 đến 11 đang chọn ở Gutter và người dùng bấm lên chữ của dòng 20
- **THEN** Inspector hiện dòng 20 và dòng 9 đến 11 vẫn đang chọn
