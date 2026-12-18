# log-compare Specification

## Purpose
TBD - created by archiving change compare-runs. Update Purpose after archive.
## Requirements
### Requirement: Lần chạy theo từ khoá bắt đầu
Hệ thống SHALL chia các dòng của một Log Space thành các lần chạy theo một từ khoá bắt đầu: mỗi dòng khớp từ khoá SHALL bắt đầu một lần chạy, và lần chạy SHALL kết thúc ngay trước dòng khớp kế tiếp hoặc ở dòng cuối của Log Space. Từ khoá SHALL được so như Search: không phân biệt hoa thường, tìm trên cả dòng, và là một regex khi công tắc regex bật. Dòng trước dòng khớp đầu tiên SHALL NOT thuộc lần chạy nào.

#### Scenario: Từ khoá lặp lại
- **WHEN** "checkout-prod" có 12 dòng chứa `Application started` và người dùng nhập từ khoá `application started`
- **THEN** danh sách có 12 lần chạy, lần thứ 3 gồm các dòng từ dòng khớp thứ 3 tới ngay trước dòng khớp thứ 4

#### Scenario: Không khớp
- **WHEN** người dùng nhập từ khoá không có trong Log Space
- **THEN** danh sách ghi "Không có dòng nào chứa …" và nút mở Compare không bấm được

### Requirement: Mở Compare
Menu chuột phải của một Log Space trên sidebar và của tab Log Space SHALL có "Compare…", và Command Palette SHALL có "Compare: New…". Lệnh SHALL mở một hộp chọn có hai bên; mỗi bên có Log Space (mặc định Log Space đang mở cho cả hai), từ khoá bắt đầu (bên phải dùng chung từ khoá bên trái cho tới khi người dùng sửa nó), và danh sách lần chạy ghi giờ bắt đầu, độ dài, số dòng và dấu ERROR khi lần chạy có dòng LEVEL ERROR. Mặc định bên phải SHALL là lần chạy gần nhất có ERROR, và bên trái là lần chạy gần nhất không có ERROR. Từ khoá đã dùng SHALL được nhớ theo Log Space và điền sẵn lần sau.

#### Scenario: Mặc định một cặp hợp lý
- **WHEN** "checkout-prod" có lần chạy #10, #11 không có ERROR và #12 có ERROR, và người dùng mở "Compare…" với từ khoá `POST /api/checkout`
- **THEN** bên trái chọn sẵn #11, bên phải chọn sẵn #12

#### Scenario: Hai Log Space
- **WHEN** người dùng đặt bên trái là "checkout-ok", bên phải là "checkout-prod", cùng từ khoá
- **THEN** mỗi bên liệt kê lần chạy của Log Space của nó

### Requirement: Ghép dòng hai bên
Mỗi bên SHALL gồm các dòng của lần chạy đã chọn qua Filter của Log Space đó, tối đa 10.000 dòng; khi vượt, bên đó SHALL bị cắt và Compare SHALL ghi "Đã cắt ở 10.000 dòng — thu hẹp Filter". Hai dòng SHALL là cùng một dòng khi cùng Source File và cùng message sau khi thay UUID, hex từ 8 ký tự, số và thời gian bằng chỗ trống. Hai bên SHALL được ghép theo thứ tự như git diff, và thời gian SHALL NOT ảnh hưởng tới việc ghép. Mỗi dòng SHALL hiện Δt tính từ dòng bắt đầu của lần chạy của nó.

#### Scenario: Cùng dòng khác số
- **WHEN** bên trái có `vnpay 200 in 214ms` và bên phải có `vnpay 200 in 2001ms` ở cùng vị trí trong thứ tự
- **THEN** hai dòng nằm cùng một hàng, và `214ms` và `2001ms` được tô vàng

#### Scenario: Dòng chỉ có một bên
- **WHEN** bên phải có `lock wait 480ms on orders` mà bên trái không có dòng tương ứng
- **THEN** dòng đó nằm ở hàng riêng, nền đỏ, và ô bên trái của hàng để trống

### Requirement: Hiển thị khác biệt
Trên cùng Compare SHALL ghi "Khác nhau từ +Δt" với Δt của chỗ khác đầu tiên và một câu ngắn nói chỗ đó (ví dụ "vnpay 200 chỉ có bên trái"); khi không có chỗ khác nào, SHALL ghi "Hai lần chạy giống nhau". Một chỗ khác SHALL là một khối dòng chỉ có ở một bên, hoặc một cặp ghép được nhưng khác LEVEL. Từ 3 hàng giống nhau liền nhau trở lên SHALL được gập thành một hàng "⋯ N dòng giống nhau", bấm vào để mở. Chú thích màu SHALL có ở chân Compare.

#### Scenario: Gập dòng giống nhau
- **WHEN** 5 hàng liền nhau giống nhau ở hai bên
- **THEN** chúng hiện thành một hàng "⋯ 5 dòng giống nhau", và bấm vào thì 5 hàng hiện ra

### Requirement: Thao tác trong Compare
Compare SHALL có: "Chỗ khác tiếp" (N) và "Chỗ khác trước" (⇧N) chọn và cuộn tới chỗ khác kế tiếp/trước, kèm bộ đếm "k / n"; "Chỉ hiện chỗ khác" ẩn các hàng giống nhau; "Mở dòng" (⏎ trên hàng đang chọn, hoặc nút khi rê chuột lên một ô) mở tab của Log Space của bên đó tại đúng dòng ấy, dùng lại tab có sẵn, và giữ tab Compare; "Đổi bên" đổi trái phải. Mở chỗ khác bằng N SHALL mở hàng đang gập nếu chỗ khác nằm trong đó.

#### Scenario: Nhảy và quay lại
- **WHEN** người dùng nhấn N tới dòng `vnpay timeout` bên phải, nhấn ⏎, rồi bấm lại tab Compare
- **THEN** tab "checkout-prod" mở tại dòng `vnpay timeout` và dòng đó được chọn; tab Compare vẫn chọn chỗ khác đó

#### Scenario: Chỉ hiện chỗ khác
- **WHEN** người dùng bật "Chỉ hiện chỗ khác"
- **THEN** chỉ còn các hàng thuộc chỗ khác, và N/⇧N vẫn đi qua chúng

### Requirement: Bên Live là ảnh chụp
Khi một bên thuộc Live Log Space, Compare SHALL dùng các dòng có lúc mở và SHALL NOT tự đổi khi có dòng mới. Khi lần chạy của bên đó có dòng mới, Compare SHALL hiện "Có dòng mới · Cập nhật"; bấm vào SHALL tính lại Compare và giữ chỗ khác đang chọn nếu nó còn.

#### Scenario: Dòng mới khi đang so
- **WHEN** bên phải là lần chạy cuối của "checkout-prod" đang Live và có thêm 4 dòng
- **THEN** các hàng không đổi, và "Có dòng mới · Cập nhật" xuất hiện

### Requirement: Tab Compare
Compare SHALL mở trong một tab riêng có dấu Compare, tên dạng "#11 ↔ #12" (kèm tên Log Space khi hai bên khác Log Space), và SHALL NOT có dòng trên sidebar. Tab Compare SHALL được giữ qua lần khởi động lại cùng hai bên, từ khoá và chỉ số lần chạy. Khi một Log Space của nó bị xoá, tab Compare SHALL đóng, và hoàn tác việc xoá SHALL mở lại tab đó.

#### Scenario: Xoá Log Space
- **WHEN** tab Compare so "checkout-ok" với "checkout-prod", người dùng xoá "checkout-ok" rồi chọn hoàn tác
- **THEN** tab Compare đóng khi xoá và mở lại khi hoàn tác
