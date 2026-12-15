## Why

Việc sắp xếp lại các nhóm trong Bottom View hiện nay vừa cứng vừa gián đoạn: các khung nhóm trên hàng tab bị khóa cứng theo thứ tự `Focus | Bookmarks | Terminal | Inspector` và không thể nắm kéo trực tiếp (muốn tách sang Trái/Phải phải mở menu chỗ đặt), còn các cột đã tách chỉ kéo được qua icon `⋮⋮` nhỏ và chỉ vẽ lớp phủ mờ chờ đến lúc thả chuột mới cập nhật bố cục. Cho phép nhấn giữ (long press) hoặc kéo trực tiếp bất kỳ khung nhóm nào để sắp xếp thứ tự và tách/gộp cột với phản hồi **live relayout** ngay dưới tay sẽ biến Bottom View thành một không gian làm việc trực quan, liền mạch.

## What Changes

- **Nhấn giữ / kéo trực tiếp trên mọi khung nhóm (`group_box`):** Bất kỳ khung nhóm nào (dù đang ở hàng tab hay đang là cột `Left`/`Right`) đều có thể nắm kéo trực tiếp bằng cách nhấn giữ `~200ms` tại chỗ (khung sáng viền accent và đổi con trỏ `Grabbing`) hoặc nhấn kéo vượt ngưỡng `8pt` (trừ trên các nút hành động và khi đang sửa tên danh sách Bookmarks). Bấm nhanh và nhấp đúp giữ nguyên hành vi chuyển tab / đổi tên như cũ.
- **Đồng nhất hình dáng khung nhóm:** Bỏ tay nắm `⋮⋮` rời ở đầu `split_bar` của các cột `Left`/`Right` và bỏ lớp phủ vùng thả tĩnh (`drop_hint` / nhãn nổi chờ thả).
- **Thứ tự thống nhất (`Layout.order`):** Dùng chung `Layout.order` (lưu trong `bottom_view.tsv`) cho cả thứ tự các khung nhóm trên hàng tab lẫn thứ tự các cột `Left`/`Right`, thay vì khóa cứng hàng tab theo `KINDS`.
- **Live Relayout theo mô hình Đường ray Tab + Bứt mép (Hướng A+):**
  - Khi con trỏ trượt trong đường ray hàng tab và vượt qua 50% tâm khung nhóm kế bên: đổi chỗ hai khung nhóm ngay lập tức.
  - Khi con trỏ kéo ra vùng mép ngoài Trái / Phải của Bottom View hoặc kéo xuống nửa Trái / Phải vùng thân: tách ngay nhóm đó thành island `Left` / `Right` và chia lại độ rộng các cột (`share_widths`) trực tiếp trong lúc kéo.
  - Khi kéo ngang qua 50% độ rộng của một cột khác: hoán đổi vị trí hai cột ngay lập tức; khi kéo nhóm cuối cùng đang ở `Tab` vượt qua tâm một cột `Left`/`Right`, cột bên kia tự chuyển vế (`Left <-> Right`) để hai cột đổi chỗ trên màn hình mà vẫn giữ neo cột `Tab` cho việc gộp lại.
  - Khi kéo một cột `Left`/`Right` đi vào đường ray hàng tab hoặc qua vùng đệm hysteresis (`~40pt`) vào thân cột `Tab`: gộp ngay về lại thành khung nhóm trên hàng tab tại khe tương ứng.
- **Chốt & hoàn tác an toàn:** Giữ snapshot `Layout` lúc bắt đầu kéo; cập nhật bố cục trực tiếp trên bộ nhớ trong suốt pha `Move` (hoãn ghi `bottom_view.tsv` cho tới khi thả chuột) và hoàn tác tức thì về snapshot ban đầu nếu người dùng nhấn `Esc` (hoặc hủy thao tác chạm).

## Capabilities

### New Capabilities

*(Không thêm capability mới — mở rộng trực tiếp hai capability hiện có của Bottom View.)*

### Modified Capabilities

- `bottom-view-layout`: Cập nhật cơ chế kéo thả trực tiếp trên khung nhóm (long press / drag slop), bản đồ vùng kéo live relayout (tách cột Left/Right, hoán đổi cột, gộp về hàng tab, bất biến neo cột Tab khi kéo, nhấn `Esc` để hoàn tác) và việc lưu thứ tự chung `order`.
- `bottom-view-tab-row`: Hàng tab vẽ các khung nhóm theo thứ tự `Layout.order` (có thể kéo đổi chỗ trực tiếp), bỏ tay nắm `⋮⋮` rời ở cột bên để khung nhóm đồng nhất ở mọi vị trí, và hiển thị trạng thái khung đang được nắm kéo (viền accent + con trỏ).

## Impact

- `crates/log_nsh/src/bottom/layout.rs`: Mở rộng các phép biến đổi trên `Layout` cho việc đổi chỗ khung trong `order`, tách/gộp/đảo vế cột giữ neo `Tab`, và giữ tương thích định dạng `bottom_view.tsv`.
- `crates/log_nsh/src/bottom/dnd.rs`: Thay `grip` (`⋮⋮`) và `drop_hint` chờ thả bằng bộ máy trạng thái kéo nhóm (timer long-press `~200ms` + ngưỡng `8pt`, snapshot hoàn tác `Esc`, hit-testing Đường ray Tab / Mép / Cột có hysteresis để cập nhật `Layout` trực tiếp trong `TouchPhase::Move`).
- `crates/log_nsh/src/bottom/view.rs` & `crates/log_nsh/src/bottom/mod.rs`: Vẽ `tab_row` theo `Layout.order`, gắn sự kiện nắm kéo + viền trạng thái đang kéo lên `group_box`, bỏ `grip` khỏi `split_bar`, và hoãn ghi `bottom_view.tsv` khi đang kéo nhóm (tương tự khi đang kéo splitter).
- `crates/log_nsh/tests/bottom_view.rs`: Cập nhật các kịch bản kiểm thử kéo `*-grip` / `panel-drop*` sang kiểm thử nhấn giữ & kéo khung nhóm với live relayout, đổi thứ tự trên hàng tab, tách/gộp Trái/Phải và hoàn tác bằng `Esc`.
