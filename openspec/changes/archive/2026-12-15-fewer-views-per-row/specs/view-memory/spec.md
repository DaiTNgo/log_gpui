## ADDED Requirements

### Requirement: Hàng không có view thừa
Mỗi hàng được dựng của Parsed View và của Focus Tab SHALL chỉ có các view sau: khung của hàng; Gutter gồm khung, số dòng, tam giác Marker khi hàng có Marker, vạch Bookmark khi hàng nằm trong Bookmark, và nút "+" khi con trỏ đang ở trên Gutter; mỗi ô đang hiện đúng một view; Time Gap và Break khi hàng có. Ô SHALL NOT có view bọc quanh chữ của nó. Gutter của hàng không có Marker SHALL NOT có view cho tam giác Marker. Đường kẻ dọc ở mép phải TIMESTAMP SHALL được vẽ một lần cho cả view, không vẽ ở từng hàng. Đường kẻ ở mép phải Gutter là viền của chính view Gutter (không có view riêng), và viền nhấn của dòng hiện tại thay nó theo hàng.

#### Scenario: Hàng thường
- **WHEN** một hàng không có Marker, không thuộc Bookmark, không có Time Gap hay Break, và con trỏ không ở trên Gutter, được dựng với 5 cột TIMESTAMP, LEVEL, MODULE, SOURCE, MESSAGE
- **THEN** Gutter của hàng có 2 view (khung và số dòng), và mỗi ô trong 5 ô là đúng một view

#### Scenario: Hàng có Marker
- **WHEN** hàng có Marker được dựng
- **THEN** Gutter của hàng có thêm đúng một view cho tam giác Marker

#### Scenario: Đường kẻ cột
- **WHEN** Parsed View đang dựng 60 hàng
- **THEN** đường kẻ ở mép phải TIMESTAMP là một view cho cả view, và không hàng nào có viền riêng ở mép phải TIMESTAMP

### Requirement: Hình thức hàng không đổi khi bớt view
Việc bớt view của hàng SHALL NOT đổi bất cứ gì người dùng thấy hay làm được ở Parsed View và Focus Tab: màu, vị trí, chiều rộng của mọi ô và đường kẻ; dòng hiện tại, Line Selection, Marker, Bookmark, Time Gap, Break, Highlight Rule, Value Color, Syntax Color, Search Match, Continuation Line; chọn text trong một ô, Selection Menu, menu chuột phải của dòng; và các nhãn trợ năng.

#### Scenario: So ảnh trước và sau
- **WHEN** cùng một Log Space có dòng hiện tại, Marker, Bookmark, Time Gap, Break, Highlight Rule, Search Match và Continuation Line được chụp ở Parsed View và Focus Tab trước và sau change, cùng kích thước cửa sổ
- **THEN** hai ảnh giống nhau

#### Scenario: Chọn text sau change
- **WHEN** người dùng bắt đầu kéo ở giữa ô MESSAGE của hàng 3 và thả ở hàng 5
- **THEN** vùng chọn dừng ở cuối ô MESSAGE của hàng 3, như trước change
