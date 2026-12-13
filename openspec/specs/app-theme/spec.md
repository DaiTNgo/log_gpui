# app-theme Specification

## Purpose
Màu của log_nsh đến từ một theme: "log_nsh Light" mặc định, các theme của Zed đi kèm, hoặc file theme định dạng Zed của người dùng. Theme được map vào các token màu của app, giữ nghĩa của màu (đỏ cho lỗi, hổ phách cho cảnh báo) và giữ chữ đọc được.
## Requirements
### Requirement: Theme quyết định mọi màu của app
Mọi màu app tự vẽ (nền, viền, chữ, accent, trạng thái lỗi/cảnh báo/thành công, Search Match, dòng đang chọn, màu level, màu cú pháp của log, 16 màu ANSI của Terminal, thanh cuộn, Highlight Rule mặc định, màu field trong trình sửa Log Format) SHALL lấy từ Theme đang dùng. Hệ thống SHALL NOT còn màu viết cứng nằm ngoài Theme, trừ màu do người dùng chọn (Marker, Highlight Rule, màu tự chọn).

#### Scenario: Đổi theme đổi cả Terminal
- **WHEN** người dùng chuyển từ "log_nsh Light" sang "One Dark" khi tab Terminal đang hiện output có màu ANSI đỏ
- **THEN** nền Terminal, chữ thường và chữ đỏ ANSI đều đổi sang màu của One Dark

#### Scenario: Màu người dùng chọn được giữ
- **WHEN** một Marker có màu tự chọn `#FF00AA` và người dùng đổi theme
- **THEN** Marker vẫn tô `#FF00AA`

### Requirement: Theme có sẵn
App SHALL có sẵn các theme: "log_nsh Light" (đúng các màu app dùng trước change này), One Light, One Dark, Ayu Light, Ayu Dark, Ayu Mirage, Gruvbox Light, Gruvbox Light Hard, Gruvbox Light Soft, Gruvbox Dark, Gruvbox Dark Hard, Gruvbox Dark Soft. "log_nsh Light" SHALL là theme mặc định. App SHALL đi kèm thông báo giấy phép MIT của các theme lấy từ Zed.

#### Scenario: Lần đầu mở app
- **WHEN** người dùng mở app lần đầu, chưa từng chọn theme
- **THEN** app dùng "log_nsh Light" và trông giống hệt trước change này

### Requirement: Theme của người dùng theo định dạng Zed
Hệ thống SHALL đọc mọi file `.json` trong thư mục `themes/` của thư mục cấu hình log_nsh theo định dạng theme của Zed (schema `https://zed.dev/schema/themes/v0.2.0.json`): một file có `name`, `author` và danh sách `themes`, mỗi theme có `name`, `appearance` (`light` hoặc `dark`) và `style`. Mỗi theme trong file SHALL thành một mục chọn được. Màu SHALL nhận cả `#RRGGBB` lẫn `#RRGGBBAA`. File không đọc được, sai JSON hay sai định dạng SHALL bị bỏ qua, SHALL NOT làm app lỗi, và SHALL được báo cùng tên file và lý do ở trang Appearance. Theme của người dùng trùng tên theme có sẵn SHALL được ghi là bị che và SHALL NOT thay theme có sẵn.

#### Scenario: Thêm theme Catppuccin
- **WHEN** người dùng bỏ file `catppuccin.json` của Zed (chứa Catppuccin Latte, Frappé, Macchiato, Mocha) vào `themes/` rồi mở danh sách Theme
- **THEN** danh sách có thêm bốn theme Catppuccin, ghi nguồn là file đó

#### Scenario: File hỏng
- **WHEN** `themes/broken.json` không phải JSON hợp lệ
- **THEN** danh sách Theme vẫn đủ các theme khác, và trang Appearance báo "broken.json" không đọc được kèm lý do

### Requirement: Key thiếu được lấp từ theme nền
Một theme SHALL được dùng dù thiếu key hay có key mang giá trị `null`. Key thiếu SHALL lấy giá trị từ theme nền cùng kiểu: "log_nsh Light" cho theme sáng, "One Dark" cho theme tối. Token của app không có key tương ứng trong Zed (ví dụ màu accent khi hover, viền mờ, nền phủ hộp thoại) SHALL được tính từ token gốc của chính theme đó, không lấy cố định.

#### Scenario: Theme chỉ có vài key
- **WHEN** một theme tối chỉ khai báo `background`, `text` và `text.accent`
- **THEN** ba màu đó lấy từ theme, mọi màu còn lại lấy từ One Dark, và màu accent khi hover được tính từ `text.accent` của theme

### Requirement: Map giữ nghĩa của màu
Khi map key của Zed sang token của app, hệ thống SHALL giữ nghĩa của màu: màu lỗi chỉ lấy từ `error`, màu cảnh báo chỉ từ `warning`, màu thành công chỉ từ `success`, accent chỉ từ `text.accent` và `border.focused`. Level INFO SHALL dùng màu chữ thường của theme, không dùng `info`. Key trong Syntax Color SHALL NOT lấy `syntax.property` hay `variable.parameter`. Number, String, Ident và Key SHALL lấy màu `syntax` tương ứng của theme (`number`, `string`, `function`, `comment.doc`) trừ khi hue của nó gần hue lỗi hoặc cảnh báo của theme (dưới 25°) hay không đọc được trên nền; khi đó SHALL lấy ứng viên kế tiếp. Search Match SHALL lấy `search.match_background` và match hiện tại lấy `search.active_match_background`.

#### Scenario: INFO trong One Light
- **WHEN** người dùng dùng One Light, nơi `info` là xanh accent
- **THEN** chữ "INFO" ở cột level có màu chữ thường của One Light, không phải xanh

#### Scenario: Number không màu hổ phách
- **WHEN** người dùng dùng One Light, nơi `syntax.number` là `#ad6e25` (gần hue cảnh báo)
- **THEN** số trong `took 182ms` không có màu hổ phách; chỉ dòng WARN có màu hổ phách

#### Scenario: Key không đỏ
- **WHEN** người dùng dùng One Light, nơi `syntax.property` là đỏ
- **THEN** Key trong `size=42` không có màu đỏ, và chỉ dòng ERROR có màu đỏ

### Requirement: Chữ đọc được trên mọi theme
Sau khi map, chữ SHALL đạt độ tương phản tối thiểu trên nền nó được vẽ lên: 7:1 cho chữ chính trên nền trang, 4.5:1 cho chữ thường (chữ phụ, accent, lỗi, cảnh báo, thành công, màu cú pháp, chữ trên nút accent), 3:1 cho gợi ý và dấu. Màu nào của theme chưa đạt SHALL được kéo về phía màu chữ chính vừa đủ để đạt, giữ hue. Nền có chữ viết lên (kết quả tìm, dòng chọn) SHALL được kéo về phía nền trang nếu cần. Mọi phần tử, kể cả overlay nằm ngoài nội dung chính, SHALL có màu chữ của theme, không rơi về màu mặc định.

#### Scenario: Màu nhạt của Ayu Light
- **WHEN** người dùng chọn Ayu Light, nơi màu cảnh báo `#F1AD49` chỉ đạt 1.9:1 trên nền
- **THEN** chữ WARN vẫn mang màu hổ phách nhưng đậm hơn, đạt ít nhất 4.5:1

#### Scenario: Danh sách theme trên theme tối
- **WHEN** đang dùng One Dark và mở danh sách theme
- **THEN** tên các theme có màu chữ sáng của One Dark, không phải màu đen

#### Scenario: Dòng có Highlight trên theme tối
- **WHEN** một quy tắc Highlight tô dòng trên theme tối
- **THEN** nền dòng đủ tối để chữ đạt 4.5:1

### Requirement: Chọn theme, xem trước và áp dụng
Người dùng SHALL chọn theme ở Settings › Appearance hoặc bằng lệnh "Theme: Select" trong Command Palette. Danh sách SHALL nhóm theme sáng và theme tối, ghi nguồn (Built in hay tên file), và lọc được theo tên. Di chuyển trong danh sách của "Theme: Select" SHALL xem trước theme đó trên cả cửa sổ; Esc SHALL trả về theme trước đó; Enter SHALL chọn. Theme được chọn SHALL áp dụng ngay trên mọi cửa sổ và mọi view đang mở (kể cả Focus Pane đã tách), không cần khởi động lại, và SHALL được giữ qua các lần mở app.

#### Scenario: Xem trước rồi huỷ
- **WHEN** người dùng đang dùng "log_nsh Light", mở "Theme: Select", di chuyển tới "Ayu Dark" rồi nhấn Esc
- **THEN** cửa sổ hiện màu Ayu Dark trong lúc xem trước và trở lại "log_nsh Light" sau Esc; cài đặt Theme không đổi

#### Scenario: Giữ qua khởi động lại
- **WHEN** người dùng chọn "Gruvbox Light" rồi thoát và mở lại app
- **THEN** app mở với Gruvbox Light

### Requirement: Theme đã chọn không còn
Nếu theme đã chọn không còn (file bị xoá, đổi tên, hay hỏng), hệ thống SHALL dùng "log_nsh Light", SHALL báo một lần tên theme không tìm thấy, và SHALL giữ tên đã chọn để dùng lại khi theme đó có lại.

#### Scenario: File theme bị xoá
- **WHEN** người dùng đã chọn "Catppuccin Mocha" rồi xoá `themes/catppuccin.json` và mở app
- **THEN** app dùng "log_nsh Light" và báo không tìm thấy "Catppuccin Mocha"; khi bỏ file lại và mở lại app, app dùng "Catppuccin Mocha"

### Requirement: Highlight Palette theo kiểu của theme
Highlight Palette SHALL dùng tông sáng khi theme đang dùng là theme sáng và tông tối khi là theme tối, để chữ trên nền tô vẫn đọc được.

#### Scenario: Marker trên theme tối
- **WHEN** một dòng có Marker màu Orange và người dùng chuyển sang One Dark
- **THEN** Marker dùng Orange tông tối, và chữ trên nó dùng màu chữ đọc rõ trên nền đó

