# context-sidebar Specification

## Purpose
Dock phải của một tab log, chạy hết chiều cao cửa sổ như dock trái (kiểu Zed), chứa ba Side Panel: Filter, Columns, Highlights. Một hàng nút ở chân dock chọn panel đang hiện; mỗi lúc chỉ một panel.

## Requirements
### Requirement: Đổi độ rộng sidebar
Cạnh trái context sidebar SHALL kéo được để đổi độ rộng, trong khoảng 280–560px, mặc định 320px. Độ rộng SHALL được nhớ.

#### Scenario: Kéo rộng
- **WHEN** người dùng kéo cạnh trái sang trái 120px
- **THEN** sidebar rộng 440px và hai ô Time Range hiện đủ giá trị

### Requirement: Dock phải chạy hết chiều cao
Dock phải SHALL bắt đầu ngay dưới thanh tiêu đề và kết thúc ở đáy cửa sổ, giống dock trái; thanh tab, view, Bottom View và status bar SHALL nằm giữa hai dock. Dock phải SHALL chỉ có ở tab log; tab Device, Settings và Log Format SHALL không có nó.

#### Scenario: Bottom View mở
- **WHEN** Bottom View đang mở và dock phải đang hiện
- **THEN** dock phải vẫn chạy xuống tới đáy cửa sổ, cạnh Bottom View, thay vì dừng ở cạnh trên của Bottom View

### Requirement: Hàng nút ở chân dock
Chân dock phải SHALL là một hàng cao bằng status bar và thẳng hàng với nó, có đúng bốn nút: Filter, Columns, Highlights (⌘⌥1, ⌘⌥2, ⌘⌥3) ở bên trái và nút ẩn dock (⌘⌥B) ở bên phải. Dock SHALL hiện đúng một panel mỗi lúc; không có Split, không đóng, không đổi thứ tự hay kéo panel đi chỗ khác. Nút của panel đang hiện SHALL sáng. Nút Filter SHALL có chấm khi Filter có điều kiện đang bật, chấm mờ khi Filter đang pause. Tooltip của mỗi nút SHALL ghi tên, phím tắt và (với Filter) số điều kiện.

#### Scenario: Chuyển panel
- **WHEN** Filter đang hiện và người dùng bấm nút Columns
- **THEN** dock hiện Columns, nút Filter vẫn có chấm vì Filter có điều kiện

### Requirement: Bấm và ẩn không làm mất gì
Bấm nút của panel đang hiện SHALL không làm gì, để một cú bấm thừa không đóng dock. Chỉ nút ẩn dock ở chân dock, nút hiện dock ở góc phải status bar và ⌘⌥B SHALL ẩn hoặc hiện dock. Nút hiện dock SHALL chỉ có mặt khi dock đang ẩn, để ở góc dưới bên phải lúc nào cũng chỉ có một nút dock phải. Ẩn dock SHALL ẩn cả Inspector hay Terminal đang dock dưới các panel; ⌘I và nút Terminal SHALL hiện chúng lại ở chỗ cũ, mở dock nếu cần. Hiện lại dock SHALL mở panel lần trước. ⌘⌥1, ⌘⌥2, ⌘⌥3 SHALL mở đúng panel đó, kể cả khi dock đang ẩn. Ẩn dock hay chuyển panel SHALL NOT đổi Filter, Columns hay Highlights, SHALL NOT pause Filter, SHALL NOT đổi dòng đang chọn, Search hay vị trí cuộn của view, và SHALL giữ chữ đang gõ dở trong ô tìm giá trị của Filter. Panel nào đang hiện và độ rộng dock SHALL được nhớ theo ứng dụng.

#### Scenario: Bấm lại nút đang sáng
- **WHEN** Filter đang hiện và người dùng bấm nút Filter lần nữa
- **THEN** không có gì thay đổi, dock vẫn mở

#### Scenario: Ẩn dock khi đang lọc
- **WHEN** Filter có 3 điều kiện và người dùng ẩn dock
- **THEN** Bottom View vẫn lọc theo 3 điều kiện đó và status bar hiện "Filter · 3"

#### Scenario: Chỉ một nút dock phải
- **WHEN** dock phải đang mở
- **THEN** status bar không có nút dock phải; chỉ chân dock có nút ẩn dock
- **WHEN** người dùng bấm nút ẩn dock
- **THEN** dock ẩn và nút hiện dock xuất hiện ở góc phải status bar, đúng chỗ nút ẩn vừa nằm

### Requirement: Filter luôn thấy được
Khi Filter có điều kiện đang bật mà panel Filter không hiện (dock ẩn hoặc dock đang ở panel khác), status bar SHALL hiện "Filter · <số điều kiện>", hoặc "Filter paused" màu mờ khi đang pause, với tooltip ghi các điều kiện. Bấm vào đó SHALL mở dock ở panel Filter. Ngoài các thao tác trên, không gì SHALL tự mở dock hay tự chuyển panel.

#### Scenario: Mở Filter từ status bar
- **WHEN** dock đang ẩn, Filter có 3 điều kiện và người dùng bấm "Filter · 3" ở status bar
- **THEN** dock mở ở panel Filter và "Filter · 3" rời khỏi status bar
