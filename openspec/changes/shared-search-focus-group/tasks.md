## 1. Search về Log Space

- [ ] 1.1 Xác nhận `Fp` và `bottom_tabs.tsv` là trạng thái của cửa sổ hay của Log Space (Open Question trong design) và ghi kết quả vào design
- [ ] 1.2 Bỏ `query` và `regex` khỏi `FTab` (`crates/log_nsh/src/focus_pane.rs`); thêm Search Expression và Regex vào trạng thái phiên của Log Space, cạnh Filter
- [ ] 1.3 Ô Search và công tắc Regex ở `view_bar.rs` / `search.rs` đọc và ghi Search của Log Space đang xem
- [ ] 1.4 `Fp.listed` tính theo (Log Space, Filter, Search); đổi Focus Tab không tính lại `listed` và không chạy lại Scan
- [ ] 1.5 Match ở Main View lấy từ Search của Log Space, không từ tab đang mở

## 2. Phần riêng của Focus Tab

- [ ] 2.1 Giữ `find`, `find_regex`, `find_filter` theo tab; `shown` tính lại khi đổi tab
- [ ] 2.2 Tab mới: Focus Find rỗng, Find Filter tắt, con trỏ vào ô Focus Find
- [ ] 2.3 "Duplicate tab" chép `find`, `find_regex`, `find_filter`
- [ ] 2.4 Đưa nhóm Focus Tab về theo Log Space trong phiên nếu 1.1 cho thấy nó đang là của cửa sổ

## 3. Tên tab và cửa sổ

- [ ] 3.1 Hàng tab của Bottom View: một Focus Tab thì không số; từ hai thì có số
- [ ] 3.2 Khi còn một tab, đặt số của nó về 1
- [ ] 3.3 Tiêu đề cửa sổ riêng: Search, thêm " · Find" khi Find Filter bật, tên Log Space khi Search rỗng; đổi theo ngay

## 4. Không nhớ qua lần mở lại

- [ ] 4.1 `bottom.rs`: thôi ghi Focus Tab vào `bottom_tabs.tsv`; bỏ qua dòng Focus Tab khi đọc file cũ; giữ phần Bookmarks lists
- [ ] 4.2 Mở Log Space (mới, mở lại, hay sau khi khởi động app): Search rỗng, Regex tắt, một Focus Tab
- [ ] 4.3 Giữ Search và nhóm Focus Tab khi tab Log Space thành Warm hay Dormant rồi được chọn lại trong cùng phiên

## 5. Bookmark

- [ ] 5.1 Ghi chú điền sẵn: Search của Log Space, text Focus Find khi Find Filter bật, tóm tắt Filter; bỏ phần rỗng

## 6. Test

- [ ] 6.1 Test: chuyển Focus Tab không đổi ô Search và không đổi Match ở Main View
- [ ] 6.2 Test: hai tab với Find Filter khác nhau liệt kê khác nhau trên cùng Search
- [ ] 6.3 Test: tab mới trống; Duplicate chép Find và Find Filter
- [ ] 6.4 Test số của tab: một tab không số, hai tab 1 và 2, không dùng lại, còn một thì về 1
- [ ] 6.5 Test tiêu đề cửa sổ riêng ở ba trường hợp và khi đổi Search
- [ ] 6.6 Test: chuyển tab Log Space qua lại giữ Search; đóng rồi mở lại Log Space thì bắt đầu lại; Filter vẫn còn
- [ ] 6.7 Test ghi chú điền sẵn của Bookmark có và không có Find Filter
- [ ] 6.8 Viết lại các test đang dựng nhiều tab với Search khác nhau (`focus_pane.rs`, `bottom_view.rs`)
- [ ] 6.9 Chạy các test của `log_nsh` liên quan (focus_pane, bottom_view, bookmarks, search), không chạy cả bộ

## 7. Tài liệu

- [ ] 7.1 Sửa `CONTEXT.md`: Search, Search Expression, Focus Tab, Focus Find, Find Filter, Bottom View, Dormant Tab
- [ ] 7.2 Ghi chú vào `openspec/changes/add-focus-pane` và `detach-focus-pane` rằng phần Search theo tab đã bị thay bởi change này
- [ ] 7.3 Chạy `openspec validate shared-search-focus-group`
