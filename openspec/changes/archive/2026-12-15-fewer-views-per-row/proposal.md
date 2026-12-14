## Why

Lúc start với một Log Space đang mở (file 7,2 MB, 16.170 dòng), log_nsh chiếm khoảng 142 MB footprint; với config trống chỉ khoảng 33 MB. Đo bằng `vmmap` và `heap` (bản debug build 13/12) cho thấy phần tăng thêm gần như toàn bộ là UI, không phải dữ liệu log:

- CoreAnimation khoảng 44 MB, gồm 742 layer có bộ nhớ vẽ riêng;
- khoảng 3.160 NSView, kéo theo khoảng 30 MB heap của nsh (element, view native, text layout) và các framework hệ thống;
- dữ liệu log (log_core, Space, regex) chỉ khoảng 6 MB.

Nguyên nhân: mỗi hàng của Parsed View và Focus Tab được dựng bằng khoảng 15 view. Trong đó, mỗi ô là một view bọc cộng với một view chữ, Gutter có một ô Marker rỗng ở hầu hết các hàng, và đường kẻ dọc của Gutter và của TIMESTAMP được vẽ lại ở từng hàng. `virtual_list` của nsh còn dựng thêm một màn hình hàng ở mỗi phía màn hình đang nhìn, nên số view nhân lên hàng nghìn. Ít view hơn thì cũng ít việc dựng khung hình hơn khi cuộn.

Đây là change đầu trong ba change đã chốt: (1) giảm view mỗi hàng, (2) Gutter cố định, (3) Column Resize Handle. Change này không đổi gì người dùng nhìn thấy. Nó cũng không được cản hai change sau: mỗi ô vẫn có chiều rộng riêng tính bằng pixel.

## What Changes

- Mỗi ô của hàng (TIMESTAMP, SOURCE, Log Name, LEVEL, MODULE, Field Column, Detected Field, MESSAGE) là **một** view chữ, tự mang chiều rộng, padding và phần cắt chữ ở mép ô. Không còn view bọc quanh chữ.
- Gutter không có view cho ô Marker khi hàng không có Marker; tam giác Marker chỉ có trên hàng có Marker.
- Đường kẻ dọc ở mép phải TIMESTAMP được vẽ một lần cho cả view, phủ lên các hàng và cuộn ngang cùng chúng. Đường kẻ ở mép phải Gutter vẫn là viền của view Gutter (không thêm view), để viền nhấn của hàng đang chọn không bị lớp phủ đè lên.
- Áp dụng cho hàng của Main View (Parsed View) và hàng của Focus Tab trong Bottom View, vì hai nơi dùng chung code.
- Hình thức không đổi: ảnh chụp trước và sau giống hệt nhau, kể cả hàng đang chọn, hàng có Marker, Bookmark, Time Gap, Break, Highlight Rule, Search Match và Continuation Line.
- Đo lại footprint lúc start và thời gian khung hình (`frame_probe`) trước và sau. Không đặt ngưỡng MB.

## Capabilities

### New Capabilities

### Modified Capabilities
- `parsed-view-fidelity`: thêm yêu cầu Các cột thẳng hàng (quy tắc Columns Line Up của CONTEXT.md): mỗi cột bắt đầu và kết thúc ở cùng một vị trí ngang trên mọi hàng và thẳng dưới Column Header, dù chữ trong ô là gì.
- `view-memory`: thêm yêu cầu hàng không có view thừa: mỗi ô là một view, ô Marker trống không có view, đường kẻ cột vẽ một lần cho view.

## Impact

- `crates/log_nsh/src/grid.rs`: `parsed_row`, `gutter`, `cell`, `text_cell`, `grid` (thêm lớp đường kẻ cột).
- `crates/log_nsh/src/focus_pane.rs`: hàng của Focus Tab, đường kẻ cột của Focus Tab.
- `crates/log_nsh/src/lib.rs`: chỗ đặt lớp đường kẻ trong vùng cuộn ngang của Main View.
- Test trong `crates/log_nsh/tests/` tìm ô theo `row_id` hoặc test id, và test chọn chữ trong ô.
- Không đổi log_core, không đổi định dạng `spaces.json`, không thêm dependency.
- Rủi ro: hiện việc chọn chữ chỉ trong một ô dựa vào view bọc là một vùng `selectable`. Nếu view chữ của nsh không tự làm vùng chọn riêng được, ô vẫn phải giữ view bọc và phần tiết kiệm của change sẽ nhỏ hơn (xem design.md).
