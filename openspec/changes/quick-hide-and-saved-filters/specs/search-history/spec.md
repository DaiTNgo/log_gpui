## ADDED Requirements

### Requirement: Gợi ý từ history khi gõ
Khi người dùng gõ trong ô Search hoặc ô Focus Find, con trỏ ở cuối text, không có vùng chọn, text không rỗng và danh sách history đang đóng, ô SHALL hiện phần còn lại của mục mới nhất trong history của ô đó thỏa cả ba điều kiện: text của mục bắt đầu bằng text đã gõ (không phân biệt hoa thường theo Unicode), mục dài hơn text đã gõ, và mục có cùng trạng thái công tắc Regex với ô. Phần gợi ý SHALL hiện ngay sau con trỏ, màu mờ, và SHALL NOT là text của ô.

- Tab, hoặc → khi con trỏ ở cuối, SHALL nhận gợi ý: text của ô thành text của mục, con trỏ ở cuối, và điều kiện chạy như khi gõ. Nhận gợi ý SHALL NOT ghi vào history. History vẫn chỉ được ghi theo requirement "Ghi một mục vào history".
- Khi không có gợi ý, Tab và → SHALL giữ nghĩa hiện có.
- Gợi ý SHALL NOT mở danh sách history, và SHALL NOT đổi nghĩa của ↑, ↓, Enter hay Esc.
- Esc SHALL ẩn gợi ý cho tới khi text đổi.

#### Scenario: Gợi ý một mục cũ
- **WHEN** history của ô Search có `timeout && payment`, Regex tắt, và người dùng gõ `time`
- **THEN** ô hiện `time` và, mờ sau con trỏ, `out && payment`

#### Scenario: Nhận gợi ý
- **WHEN** gợi ý `out && payment` đang hiện và người dùng nhấn Tab
- **THEN** ô ghi `timeout && payment`, Match được tính lại, và history không đổi

#### Scenario: Mục mới nhất thắng
- **WHEN** history có `timeout` (mới hơn) và `timestamp`, và người dùng gõ `tim`
- **THEN** gợi ý là `eout`

#### Scenario: Khác công tắc Regex
- **WHEN** mục duy nhất bắt đầu bằng `time` là regex `time(out|d)`, và công tắc Regex của ô đang tắt
- **THEN** không có gợi ý

#### Scenario: ↓ vẫn đi tới Match
- **WHEN** gợi ý đang hiện và người dùng nhấn ↓
- **THEN** view tới Match kế tiếp của text đã gõ, và gợi ý vẫn hiện
