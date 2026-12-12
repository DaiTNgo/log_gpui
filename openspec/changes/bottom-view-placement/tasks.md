## 1. Chỗ đặt

- [ ] 1.1 Trong `crates/log_nsh/src/bottom.rs`, đổi `Place` thành `Tab, Left, Right, Window`; sửa `key()` và hàm đọc: `split` → Right, `float` → Tab
- [ ] 1.2 Giữ ràng buộc một phần split: đặt vào Left hay Right đưa phần đang split về Tab
- [ ] 1.3 Vẽ phần ở Left bên trái nhóm tab (đảo thứ tự của bố cục split hiện có); dùng chung tỉ lệ đã nhớ
- [ ] 1.4 Xoá mọi nhánh `Place::Float`: khung nổi, kéo header để dời, kéo góc đổi cỡ, vùng "Drop here to float" (`bottom.rs`, `focus_pane.rs`, `terminal.rs`, `inspector.rs`)

## 2. Icon và menu chỗ đặt

- [ ] 2.1 Thay hai nút "Split right" và "Dock" ở header nhóm bằng một icon maximize mở menu: Left, Right, Open in new window, Back to tab; dấu tích ở chỗ đang dùng
- [ ] 2.2 Cùng icon ở header của phần đang ở Left / Right (thay "Move the Inspector / Terminal", "Back to a tab", "Close the split")
- [ ] 2.3 Menu chuột phải trên tab của Bottom View có cùng các mục chỗ đặt
- [ ] 2.4 Tooltip của icon: "Move: left, right, new window"

## 3. Kéo thả và lệnh

- [ ] 3.1 Kéo tay nắm: thả vào vùng tab, Left, Right thì đặt ở đó; thả nơi khác thì giữ chỗ cũ
- [ ] 3.2 Danh sách lệnh "Move Inspector/Terminal": to a Tab, to the Left, to the Right, to a New Window; bỏ Floating
- [ ] 3.3 `crates/log_core/src/keymap.rs`: bỏ lệnh `*_float`, thêm lệnh Left, giữ id `*_split` cho Right; Shortcut đã gán cho lệnh bị bỏ được bỏ qua khi đọc `keymap.json`

## 4. Hiện/ẩn

- [ ] 4.1 Bỏ `shown` khỏi phần lưu cho cả app của `Layout`; giữ hiện/ẩn và cờ "đã tự mở" trong trạng thái phiên của Log Space
- [ ] 4.2 Mở một Log Space (mới, mở lại, sau khởi động): Bottom View ẩn
- [ ] 4.3 Tự mở một lần: khi Search từ rỗng thành khác rỗng, hoặc người dùng thêm điều kiện Filter; không tính Filter khôi phục
- [ ] 4.4 Người dùng bật hay tắt bằng ⌘J hoặc nút status bar thì đặt cờ, không tự mở nữa
- [ ] 4.7 Bỏ nút ẩn (▾) ở cuối hàng tab của Bottom View; sửa test đang bấm nút này
- [ ] 4.5 ⌘I, ⌃`, New Focus Tab vẫn mở Bottom View ở phần tương ứng
- [ ] 4.6 Phần ở Window không bị ảnh hưởng khi Bottom View ẩn

## 5. Test

- [ ] 5.1 Test chỗ đặt: Left, Right, chỉ một phần split, Back to tab, Open in new window
- [ ] 5.2 Test đọc `bottom_view.tsv` cũ có `float` và `split`
- [ ] 5.3 Test menu của icon có đúng mục và dấu tích; không còn nút "Split right", "Dock"
- [ ] 5.4 Test thả ngoài vùng sáng giữ chỗ cũ
- [ ] 5.5 Test Command Palette có bốn lệnh dời cho mỗi phần, không có Floating
- [ ] 5.6 Test mặc định ẩn; ⌘J bật khi chưa có Search và Filter; giữ khi chuyển tab Log Space; ẩn lại sau khi mở lại
- [ ] 5.7 Test tự mở ở Search đầu tiên và Filter đầu tiên; đã ẩn thì ở yên; Filter khôi phục không tự mở
- [ ] 5.8 Sửa các test đang giả định Bottom View hiện sẵn (`bottom_view.rs`, `focus_pane.rs`, `bookmarks.rs`, `live.rs`)
- [ ] 5.9 Chạy các test của `log_nsh` liên quan, không chạy cả bộ

## 6. Tài liệu

- [ ] 6.1 Sửa `CONTEXT.md`: Bottom View (bỏ float, Left/Right, một icon chỗ đặt, mặc định ẩn), Inspector, Focus Window
- [ ] 6.2 Chạy `openspec validate bottom-view-placement`
