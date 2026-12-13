## MODIFIED Requirements

### Requirement: Icon và menu chỗ đặt
Khung của nhóm đang mở trong hàng tab của Bottom View, và hàng tab của phần đang ở Left hay Right, SHALL có đúng một icon chỗ đặt. Bấm icon SHALL mở menu gồm "Left", "Right", "Open in new window", và "Back to tab" khi phần đó không ở Tab; mục ứng với chỗ đang dùng SHALL có dấu tích. Bấm icon SHALL NOT tự đổi kích thước hay chỗ đặt của phần. Khung SHALL NOT có nút riêng "Split right" hay "Dock". Menu chuột phải trên một tab của Bottom View SHALL có cùng các mục chỗ đặt. Với nhóm có nhiều tab (Focus Tab, Bookmarks), menu SHALL tác động lên tab đang mở của nhóm.

#### Scenario: Mở menu
- **WHEN** Inspector đang là tab đang mở và người dùng bấm icon chỗ đặt
- **THEN** menu có "Left", "Right" và "Open in new window", không có "Back to tab"

#### Scenario: Back to tab
- **WHEN** Inspector đang ở Right và người dùng bấm icon chỗ đặt ở hàng tab của nó rồi chọn "Back to tab"
- **THEN** Inspector trở lại hàng tab và Bottom View không còn chia đôi

#### Scenario: Open in new window
- **WHEN** người dùng chọn "Open in new window" cho Terminal
- **THEN** Terminal mở trong một cửa sổ riêng, và hàng tab có chip để đưa nó về

#### Scenario: Bấm icon không đổi gì
- **WHEN** người dùng bấm icon chỗ đặt rồi nhấn Esc
- **THEN** kích thước và chỗ đặt của mọi phần như trước
