## Why

Hiện mỗi Focus Tab có Search Expression riêng, nên ô Search ở Main View đổi nội dung mỗi khi bấm một tab ở Bottom View, và để hiểu một tab đang liệt kê gì phải nhớ Search của từng tab. Người dùng muốn mô hình đơn giản hơn: Search ở Main View là của cả Log Space và đưa kết quả xuống cả nhóm Focus Tab; mỗi tab chỉ là một cách soi kết quả đó bằng Focus Find và Find Filter riêng.

## What Changes

- **Một Search Expression cho mỗi Log Space**, kèm công tắc Regex của nó. Mọi Focus Tab nhận cùng tập dòng qua Filter và Search. **BREAKING**: Focus Tab không còn Search Expression riêng; ô Search không đổi khi chuyển Focus Tab.
- **Mỗi Focus Tab giữ riêng**: text Focus Find, công tắc Regex của Focus Find, và Find Filter.
- **Tên Focus Tab**: khi chỉ có một Focus Tab, tab không có số; từ hai tab, mỗi tab có số 1, 2, …; khi chỉ còn một tab, nó trở lại không số.
- **Tiêu đề cửa sổ riêng** của một Focus Tab là Search Expression, thêm text Focus Find khi Find Filter của tab đang bật.
- **Không nhớ qua lần mở lại**: đóng rồi mở lại Log Space, hoặc thoát rồi mở lại app, thì Search rỗng và nhóm Focus Tab bắt đầu lại với một tab, Focus Find rỗng, Find Filter tắt. **BREAKING**: trước đây các Focus Tab cùng Search Expression được lưu. Trong cùng một phiên, chuyển sang tab Log Space khác rồi quay lại vẫn giữ nguyên.
- **Ghi chú điền sẵn của Bookmark** tạo từ Focus Tab lấy Search của Log Space, thêm text Focus Find khi Find Filter bật, rồi tóm tắt Filter.
- Find Filter được giữ nguyên như một tính năng.

**Ngoài phạm vi:**
- History của Search và Focus Find: change `search-and-find-history`.
- Vị trí các phần của Bottom View và việc mặc định ẩn: change `bottom-view-placement`.
- Filter, Highlight Rule, Marker, Bookmark: vẫn được nhớ như hiện tại.
- Cú pháp Search Expression và Focus Find: không đổi.

## Capabilities

### New Capabilities

- `focus-group`: Search chung của Log Space, phần riêng của mỗi Focus Tab, cách đặt tên tab và cửa sổ, và việc không nhớ qua lần mở lại.

### Modified Capabilities

- `log-space-persistence`: requirement "Log Space được lưu qua lần khởi động" bỏ "các Focus Tab cùng Search Expression" khỏi những thứ được giữ.
- `bookmark`: requirement "Bookmark từ Bottom View" đổi nguồn của ghi chú điền sẵn.

## Impact

- `crates/log_nsh/src/focus_pane.rs`: `FTab` bỏ `query` và `regex`; Search và Regex chuyển về trạng thái của Log Space; `Listed` tính một lần cho cả nhóm thay vì theo tab.
- `crates/log_nsh/src/search.rs`, `view_bar.rs`: ô Search đọc và ghi Search của Log Space.
- `crates/log_nsh/src/bottom.rs`: nhãn tab theo số lượng; `bottom_tabs.tsv` thôi lưu Focus Tab (vẫn lưu các danh sách Bookmarks); tiêu đề cửa sổ riêng.
- `crates/log_nsh/src/marks.rs` / `bookmarks.rs`: ghi chú điền sẵn.
- `crates/log_nsh/tests/focus_pane.rs`, `bottom_view.rs`, `bookmarks.rs`.
- `CONTEXT.md`: Search, Search Expression, Focus Tab, Focus Find, Find Filter, Bottom View, Dormant Tab. Các change chưa archive `add-focus-pane`, `detach-focus-pane` mô tả mô hình cũ.
