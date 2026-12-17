## Why

Kéo thả một nhóm trong Bottom View hiện giờ chỉ chốt bố cục lúc thả chuột. Trong lúc kéo, người dùng chỉ thấy nhãn đi theo con trỏ và không biết thả xuống thì nhóm sẽ rơi vào đâu. Bản tự viết trước đây đổi bố cục ngay khi kéo. Đến khi chuyển sang drag and drop của nsh (commit `ff5e5987`) thì không giữ được cách đó: nsh 0.10.0 kết thúc cú kéo khi view nguồn kéo bị gỡ ra (`drag_released`), mà mỗi lần đổi bố cục Bottom View lại dựng lại phần thân trong `dynamic()`, kéo theo cả icon chỗ đặt.

Video tham chiếu (cách kéo tab trong khung của Claude app) cho thấy một cách vừa rõ ràng vừa làm được trên nsh: trong lúc kéo, cấu trúc view không đổi; chỉ có tab dịch chỗ trên hàng tab và một vùng thả được tô sáng trong thân.

## What Changes

- **Trên hàng tab:** khi kéo một nhóm Tab dọc hàng tab, các khung nhóm khác trượt sang nhường chỗ ngay lập tức. `order` chỉ đổi khi thả. Trong lúc kéo, các khung chỉ dịch về mặt hiển thị và không node nào bị dựng lại.
- **Trong thân Bottom View:** khi con trỏ ở một vùng sẽ đổi bố cục nếu thả (tách sang Left/Right, gộp về hàng tab, đổi chỗ hai cột, lật cột quanh nhóm Tab duy nhất), Bottom View vẽ một lớp phủ viền accent đúng vùng nhóm sẽ chiếm, kèm nhãn "Move here". Ở những chỗ thả xuống không đổi gì (giữa thân cột Tab), không có lớp phủ.
- Thả chuột chốt đúng thứ lớp phủ hoặc vị trí trên hàng tab đang báo trước. Thả ở chỗ không có báo trước thì bố cục giữ nguyên.
- **BREAKING (spec):** giữa thân cột Tab trở thành vùng chết. Trước đây, khi nhóm Tab được thả ở bất kỳ đâu trong thân (lúc hàng tab có ≥2 nhóm), nó luôn tách sang Left hoặc Right tùy nửa thân. Giờ chỉ dải mép trái/phải mới tách.
- Bỏ câu "không cần lớp phủ vùng thả tĩnh" trong spec. Lớp phủ giờ là một phần của behavior, nhưng chỉ hiện theo con trỏ trong lúc kéo, không chờ sẵn.
- Esc (nsh tự hủy cú kéo) bỏ lớp phủ, trả các khung về chỗ cũ, và không đổi bố cục.
- Nguồn kéo vẫn là icon chỗ đặt (`{id}-place`), không đổi.

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `bottom-view-layout`: Requirement "Kéo thả một phần" thêm phần báo trước trong lúc kéo (tab dịch chỗ trên hàng tab, lớp phủ vùng thả kèm "Move here"), thêm vùng chết giữa thân cột Tab, và sửa lại các scenario cùng câu về Esc.

## Impact

- `crates/log_nsh/src/bottom/dnd.rs`: tách `apply_drop_layout` thành một hàm thuần quyết định kế hoạch thả từ vị trí và hình học đã đo, cộng một hàm áp dụng kế hoạch đó. Thêm state "kế hoạch đang báo trước" cho Bottom View.
- `crates/log_nsh/src/bottom/view.rs`: thêm `on_drag_over` / `on_drag_leave` trên Bottom View. Thêm lớp phủ đặt ngoài `dynamic()`. Thêm offset hiển thị cho các group box trên hàng tab.
- `crates/log_nsh/src/bottom/mod.rs`: thêm signal cho kế hoạch đang báo trước và offset của hàng tab.
- `crates/log_nsh/tests/bottom_view.rs`: test cho hàm quyết định và cho lớp phủ, offset trong lúc kéo.
- `openspec/specs/bottom-view-layout/spec.md`: delta cho requirement kéo thả.
- Không thêm dependency. Vẫn dùng nsh 0.10.0. Có một spike: dịch group box mà không cần transform (chưa tìm thấy API translate trong nsh 0.10.0) và kiểm tra độ mượt trên WARP (Cloud PC không có GPU).
