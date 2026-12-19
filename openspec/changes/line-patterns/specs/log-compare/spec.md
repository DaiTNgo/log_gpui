## MODIFIED Requirements

### Requirement: Ghép dòng hai bên
Mỗi bên SHALL gồm các dòng của lần chạy đã chọn qua Filter của Log Space đó, tối đa 10.000 dòng; khi vượt, bên đó SHALL bị cắt và Compare SHALL ghi "Đã cắt ở 10.000 dòng — thu hẹp Filter". Hai dòng SHALL là cùng một dòng khi cùng Source File và cùng message sau khi thay UUID, hex từ 8 ký tự, số, thời gian, giá trị sau `tên=` (giá trị trong ngoặc kép tới dấu đóng; giá trị rỗng giữ nguyên) và URL hoặc path từ hai đoạn trở lên bằng chỗ trống, bằng đúng hàm chuẩn hoá Patterns dùng. Những giá trị đó khác nhau SHALL được tô vàng và SHALL NOT là khác biệt. Hai bên SHALL được ghép theo thứ tự như git diff, và thời gian SHALL NOT ảnh hưởng tới việc ghép. Mỗi dòng SHALL hiện Δt tính từ dòng bắt đầu của lần chạy của nó.

#### Scenario: Cùng dòng khác số
- **WHEN** bên trái có `vnpay 200 in 214ms` và bên phải có `vnpay 200 in 2001ms` ở cùng vị trí trong thứ tự
- **THEN** hai dòng nằm cùng một hàng, và `214ms` và `2001ms` được tô vàng

#### Scenario: Dòng chỉ có một bên
- **WHEN** bên phải có `lock wait 480ms on orders` mà bên trái không có dòng tương ứng
- **THEN** dòng đó nằm ở hàng riêng, nền đỏ, và ô bên trái của hàng để trống

#### Scenario: Cùng dòng khác giá trị sau tên= và URL
- **WHEN** bên trái có `GET https://api.example.com/v1/cart/52 user=u41` và bên phải có `GET https://api.example.com/v1/cart/7 user=u4` ở cùng vị trí trong thứ tự
- **THEN** hai dòng nằm cùng một hàng, URL và `u41`/`u4` được tô vàng, và hàng đó không là khác biệt
