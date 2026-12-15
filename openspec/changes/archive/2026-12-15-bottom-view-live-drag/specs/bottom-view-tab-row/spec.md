## MODIFIED Requirements

### Requirement: Mỗi nhóm một khung
Hàng tab SHALL vẽ mỗi nhóm có mặt (Focus, Bookmarks, Terminal, Inspector) trong một khung riêng có viền và góc vuông, các khung cách nhau 8 px, xếp từ trái sang phải theo đúng thứ tự chung (`order`) của Bottom View. Các tab trong một khung SHALL nằm sát nhau, góc vuông, ngăn nhau bằng một vạch dọc cao hết khung cùng màu viền khung. Tab không mở SHALL sẫm nhẹ khi chuột ở trên; tab đang mở SHALL NOT đổi khi chuột ở trên. Nhóm không có tab nào ở hàng tab (đang ở Left, Right hay Window, hoặc Terminal ở Log Space không có Device) SHALL NOT có khung trong hàng tab. Thanh tiêu đề của phần ở Left hay Right SHALL dùng cùng khung nhóm đó và SHALL NOT có tay nắm `⋮⋮` rời bên ngoài khung. Khi một nhóm đang ở chế độ nắm kéo, khung của nhóm đó SHALL nổi viền màu accent và hiển thị con trỏ kéo.

#### Scenario: Ba Focus Tab và hai danh sách
- **WHEN** Log Space có ba Focus Tab và hai danh sách Bookmarks, cả hai nhóm ở Tab
- **THEN** ba Focus Tab nằm chung một khung, hai danh sách nằm chung một khung khác, và giữa hai khung có khe

#### Scenario: Thứ tự khung nhóm theo order
- **WHEN** thứ tự chung `order` của Bottom View là `Inspector, Bookmarks, Focus, Terminal` và các nhóm đều ở Tab trên một file tĩnh
- **THEN** hàng tab vẽ ba khung từ trái sang phải theo thứ tự `Inspector`, `Bookmarks`, `Focus`

#### Scenario: Inspector ở Left không có tay nắm rời
- **WHEN** Inspector đang ở Left
- **THEN** hàng tab không có khung Inspector, và thanh tiêu đề của cột Inspector ở Left hiện khung nhóm Inspector đồng nhất mà không có icon `⋮⋮` rời

#### Scenario: Khung sáng viền khi đang nắm kéo
- **WHEN** người dùng nhấn giữ khung Bookmarks đủ ngưỡng vào chế độ kéo
- **THEN** khung Bookmarks đổi viền sang màu accent cho tới khi thả chuột hoặc nhấn `Esc`
