# command-palette Specification

## Purpose
Command Palette: một ô nổi để chạy bất kỳ Command nào bằng cách gõ tên, mở bằng ⌘K. Mỗi Command hiện kèm Shortcut của nó, lấy từ Keymap; cách đổi Shortcut do trang Keymap của spec `settings` quy định.

## Requirements

### Requirement: Mở và đóng Command Palette
Hệ thống SHALL mở Command Palette bằng ⌘K hoặc nút ⌘K trên title bar, thành một ô nổi ở giữa phía trên cửa sổ, ô gõ có sẵn con trỏ. Esc, bấm ra ngoài ô, hoặc chạy một Command SHALL đóng Command Palette. Đóng Command Palette SHALL xoá chữ đã gõ.

#### Scenario: Mở bằng phím
- **WHEN** người dùng đang xem Log Space "api-prod" và nhấn ⌘K
- **THEN** Command Palette mở với ô gõ trống và con trỏ nằm trong ô

#### Scenario: Đóng bằng Esc
- **WHEN** người dùng gõ "err" rồi nhấn Esc
- **THEN** Command Palette đóng, và lần mở sau ô gõ trống

### Requirement: Dòng Command
Mỗi dòng của Command Palette SHALL ghi tên Command theo dạng "Nhóm: việc", ví dụ "Navigate: Next Error", phần nhóm nhạt hơn phần việc. Dòng SHALL hiện ở bên phải Shortcut hiện tại của Command theo Keymap, và không hiện gì nếu Command không có Shortcut. Command bật/tắt SHALL có nhãn On hoặc Off theo trạng thái hiện tại. Command có Shortcut do người dùng đổi SHALL có nhãn "Changed". Terminal Command của Project SHALL có nhãn "Project", của người dùng SHALL có nhãn "User". Trong Live Log Space, Terminal Command SHALL hiện dạng "Run /restart on prod-2" với tên Device của space, và SHALL NOT hiện nếu nó không chạy được trên Connection Type của Device đó.

#### Scenario: Shortcut đã đổi
- **WHEN** người dùng đã đổi Shortcut của "Bookmark: Add Lines" từ ⌘D thành B trên trang Keymap
- **THEN** dòng "Bookmark: Add Lines" trong Command Palette hiện B và nhãn "Changed"

#### Scenario: Command bật/tắt
- **WHEN** sidebar phải đang đóng
- **THEN** dòng "Dock: Right Sidebar" có nhãn Off

### Requirement: Danh sách khi chưa gõ
Khi ô gõ trống, Command Palette SHALL hiện nhóm "Recently used" gồm tối đa 5 Command chạy gần nhất, cái gần nhất ở trên, rồi nhóm "All commands" gồm các Command còn lại. Dòng đầu tiên SHALL được chọn sẵn. Recently used SHALL được giữ qua các lần khởi động lại.

#### Scenario: Chạy lại lệnh vừa dùng
- **WHEN** người dùng vừa chạy "Navigate: Next Error" qua Command Palette rồi mở lại Command Palette
- **THEN** "Navigate: Next Error" đứng đầu nhóm Recently used và đang được chọn, nên Enter chạy lại nó

### Requirement: Tìm Command theo từ
Khi người dùng gõ, Command Palette SHALL chỉ giữ các Command có tên chứa mọi từ đã gõ, không phân biệt hoa thường; từ cách nhau bằng khoảng trắng và có thể khớp ở bất kỳ đâu trong tên. Hệ thống SHALL NOT khớp theo kiểu nhặt từng chữ rời rạc. Phần chữ khớp SHALL được tô đậm bằng màu nhấn. Kết quả SHALL được xếp theo vị trí khớp đầu tiên trong tên, và dòng đầu SHALL được chọn sẵn. ↑ và ↓ SHALL đổi dòng được chọn; Enter hoặc bấm vào dòng SHALL chạy Command đó. Đáy Command Palette SHALL ghi số Command đang hiện.

#### Scenario: Gõ hai từ
- **WHEN** người dùng gõ "go time"
- **THEN** "Navigate: Go to Time…" hiện ra với "Go" và "Time" được tô đậm

#### Scenario: Không khớp chữ rời
- **WHEN** người dùng gõ "wrap"
- **THEN** "Workspace: Open Files…" không hiện ra, dù các chữ w, r, a, p có lần lượt trong tên của nó

### Requirement: Chỉ hiện Command dùng được ở tab đang xem
Command Palette SHALL chỉ hiện các Command dùng được ở tab đang xem. Ở tab Settings, tab Device hay tab Log Format, các Command chỉ dùng được trên log (Marker, Highlight, Bookmark, Navigate, Search, Inspector, Live, Log Format của file) SHALL bị ẩn, và đáy Command Palette SHALL ghi rằng các lệnh của log đang bị ẩn. Ô gõ SHALL ghi tab mà Command Palette đang làm việc, ví dụ "in api-prod" hay "in Settings".

#### Scenario: Mở trong Settings
- **WHEN** người dùng mở Command Palette khi đang ở tab Settings
- **THEN** không có "Navigate: Next Error" hay "Bookmark: Add Lines", còn "Workspace: Open Files…" vẫn có

### Requirement: Đổi Shortcut từ Command Palette
Khi chuột ở trên một dòng, dòng đó SHALL hiện nút bàn phím. Bấm nút SHALL đóng Command Palette, mở tab Settings ở trang Keymap, và đặt dòng của đúng Command đó vào trạng thái chờ nhấn Shortcut mới. Bấm nút SHALL NOT chạy Command.

#### Scenario: Đổi phím của Bookmark
- **WHEN** người dùng rê chuột lên "Bookmark: Add Lines" và bấm nút bàn phím
- **THEN** tab Settings mở ở trang Keymap, dòng "Bookmark: add lines" đang chờ phím mới, và không có Bookmark nào được tạo

### Requirement: Không có Command nào khớp
Khi không có Command nào khớp chữ đã gõ, Command Palette SHALL nói rõ là không có lệnh nào khớp, và SHALL có nút "Search settings for …" mở tab Settings với ô Search settings đã điền sẵn chữ đó.

#### Scenario: Gõ tên một cài đặt
- **WHEN** người dùng gõ "density" vào Command Palette
- **THEN** Command Palette báo không có lệnh nào khớp; bấm "Search settings for “density”" thì tab Settings mở và liệt kê Density
