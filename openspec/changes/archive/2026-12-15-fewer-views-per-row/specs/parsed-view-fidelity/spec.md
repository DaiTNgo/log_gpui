## ADDED Requirements

### Requirement: Các cột thẳng hàng
Trong một view (Parsed View, hoặc một Focus Tab của Bottom View), mỗi cột SHALL bắt đầu và kết thúc ở cùng một vị trí ngang trên mọi hàng, và SHALL nằm thẳng dưới Column Header của nó, dù chữ trong ô là gì: ký tự rộng (chữ Hán, Nhật, Hàn), emoji, ký tự kết hợp, chữ viết từ phải sang trái hay ký tự tab. Chữ dài hơn cột SHALL NOT đẩy cột bên cạnh đi. Parsed View và Bottom View SHALL thẳng hàng riêng trong từng view.

#### Scenario: Ký tự rộng trong MODULE
- **WHEN** hàng 4 có MODULE là `日本語` và hàng 5 có MODULE là `api`
- **THEN** ô MESSAGE của hàng 4 và hàng 5 bắt đầu ở cùng một vị trí ngang, thẳng dưới Column Header MESSAGE

#### Scenario: Chữ viết từ phải sang trái
- **WHEN** một hàng có MODULE chứa chữ Arabic
- **THEN** chữ Arabic chỉ nằm trong ô MODULE của hàng đó, và các ô sau nó bắt đầu ở cùng vị trí như ở các hàng khác

#### Scenario: Giá trị dài hơn cột
- **WHEN** giá trị MODULE của một hàng dài hơn chiều rộng cột MODULE
- **THEN** phần thừa bị cắt ở mép phải ô MODULE, và ô kế tiếp vẫn bắt đầu ở vị trí như ở các hàng khác

#### Scenario: Đường kẻ cột
- **WHEN** người dùng cuộn ngang Parsed View
- **THEN** đường kẻ ở mép phải Gutter và ở mép phải TIMESTAMP nằm thẳng hàng trên mọi hàng và đi cùng các cột của chúng
