## Why

Hàng tab của Bottom View đánh dấu tab đang mở bằng bốn thứ cùng lúc: nền trắng cho cả nhóm, chữ đậm, gạch accent lơ lửng dưới tab, và một dải nút trắng kéo dài tới cuối hàng. Dải trắng đó trông như ô nhập liệu, cắt hàng tab làm đôi, đẩy Bookmarks, Terminal, Inspector ra rìa, và người dùng không đọc được tab nào thuộc nhóm nào. Status bar cũng đánh dấu nút đang bật bằng nền accent nhạt, nặng hơn cần thiết cho một thanh phụ.

## What Changes

- Khi chưa phần nào tách sang Left/Right, Bottom View phẳng, sát Main View. Khi có phần tách ra, mỗi phần là một island: khối bo góc có viền, trên nền tối hơn, cách nhau một khe. Main View, các dock và status bar giữ nguyên, phẳng.
- Mỗi nhóm của hàng tab (Focus, Bookmarks, Terminal, Inspector) là một khung riêng, các khung cách nhau 8 px.
- Tab cao hết hàng, kiểu dính: tab đang mở mang nền của vùng nội dung và không có viền đáy, nên liền với nội dung; các tab khác nằm trên nền của hàng, ngăn nhau bằng vạch dọc cao hết khung; khung và tab đều góc vuông. Bỏ gạch accent và viên trắng.
- Khi phần người dùng đang làm việc không phải Bottom View (không lit), tab đang mở vẫn dính, chữ chuyển sang màu phụ.
- Hành động của một nhóm nằm trong khung của nhóm, sau tab cuối: Focus có +, Copy, chỗ đặt; Bookmarks có +, Copy, ⋯, chỗ đặt; Terminal có ghi chú ngắn và chỗ đặt; Inspector có "file · dòng", Pretty và chỗ đặt. Chỉ nhóm đang mở hiện hành động, sau một vạch dọc cao hết khung; rê chuột không làm hiện gì thêm, nên hàng tab không bao giờ xô.
- Bỏ dải hành động trắng riêng ở cuối hàng tab. Đường dẫn file của Inspector chuyển vào tooltip của "file · dòng".
- × trên một tab chỉ hiện khi rê chuột lên tab đó, nhưng luôn giữ chỗ; nhóm một tab không có ×.
- Nút bật tắt ở status bar và ở footer của các dock: khi bật chỉ icon đổi sang accent, không còn nền accent nhạt. (Đã làm trong code, change này ghi lại.)

## Capabilities

### New Capabilities
- `bottom-view-tab-row`: hình dạng của Bottom View và hàng tab của nó: island khi có phần tách ra, khung nhóm, tab dính, trạng thái lit, chỗ của hành động nhóm, nút × và việc rê chuột không xô hàng.
- `status-bar-toggles`: cách nút bật tắt ở status bar và footer dock cho biết đang bật.

### Modified Capabilities
- `bottom-view-layout`: icon chỗ đặt nằm trong khung của nhóm đang mở (không còn "header của nhóm đang mở").
- `focus-tab`: nút Copy của Focus Tab nằm trong khung nhóm Focus, cạnh nút + tạo Focus Tab.
- `bookmark-list`: nút Copy và ⋯ của danh sách nằm trong khung nhóm Bookmarks, cạnh nút + tạo danh sách.

## Impact

- `crates/log_nsh/src/bottom/view.rs`: `tab_of`, `tab_text`, `focus_tab`, `actions`, `tab_row`, `group_tabs`, `split_bar`, `bottom_view`.
- `crates/log_nsh/src/kit.rs` (đã có `bar_btn`), `status_bar.rs`, `right_dock.rs`, `devices/tab.rs`, `devices/files.rs` (đã đổi).
- `crates/log_nsh/src/inspector.rs`: `where_text` nhận tooltip đường dẫn thay cho `path_text` trên hàng tab.
- Palette: có thể cần một token nền cho vùng quanh island (lấy từ `background` của theme Zed). Không đổi dữ liệu, không đổi phím tắt.
- Test GUI tìm `…-lit` và `bv-actions` cần cập nhật.
