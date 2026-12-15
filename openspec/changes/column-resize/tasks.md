## 1. Độ rộng đặt tay trong Cols

- [x] 1.1 Thêm `ManualWidth { px, font }` và `widths: BTreeMap<String, ManualWidth>` vào `state::Cols`, `#[serde(default)]` trong `SavedCols` để file cũ vẫn đọc được
- [x] 1.2 Thêm các thao tác trên `Cols`: đặt độ rộng một cột, Auto-fit một cột, Auto-fit mọi cột; độ rộng giữ nguyên khi cột bị tắt
- [ ] 1.3 Test đơn vị: lưu rồi đọc lại `Cols` có `widths`; file không có `widths` cho ra mọi cột Auto (đã viết, chưa chạy)

## 2. Tính độ rộng hiển thị

- [x] 2.1 Hằng `FLOOR = 40.0` trong `grid.rs`; `col_widths` lấy Manual (nhân tỉ lệ cỡ chữ) nếu có, ngược lại Auto, rồi kẹp ở `FLOOR`
- [x] 2.2 Giữ `auto_seen` theo Log Space đang mở để cột Auto chỉ lớn dần (Clear, bớt file không làm hẹp); Auto-fit và đổi cỡ chữ đặt lại nó
- [x] 2.3 Effect trong `lib.rs`: thay đổi do dữ liệu (batch Live, index dần) được gộp, áp dụng tối đa một lần mỗi frame; thay đổi do người dùng áp dụng ngay
- [ ] 2.4 Test đơn vị cho phép tính: Manual thắng Auto, sàn, tỉ lệ cỡ chữ, Auto không co lại sau khi `max_chars` nhỏ đi (đã viết, chưa chạy)

## 3. "…" khi cột hẹp

- [x] 3.1 `cell()` và tên cột trong `column_header` dùng `.truncate()`; `message_cell` giữ nguyên
- [ ] 3.2 Bỏ đoạn "Not covered" trong `tests/columns_line_up.rs` và thêm trường hợp giá trị dài hơn cột: cell kết thúc bằng "…", cột sau vẫn bắt đầu đúng chỗ (đã viết, chưa chạy)

## 4. Column Resize Handle và vạch dẫn

- [x] 4.1 Strip tay nắm ở cạnh phải mỗi header cell trừ MESSAGE, con trỏ `ColResize`, ở cả `column_header` của Main View và Bottom View (test id `<id>-resize-<key>`)
- [x] 4.2 Trạng thái kéo `resize: Signal<Option<Resize>>` và `guide_x`; `on_touch` Start/Move chỉ đổi `guide_x` (kẹp ở sàn), End ghi `Cols.widths` một lần, Cancel không ghi
- [x] 4.3 Vạch dẫn: một view `absolute`, `pointer_events: None`, phủ trên view đang kéo, kèm nhãn độ rộng; lớp phủ giữ con trỏ col-resize khi chuột ra khỏi strip
- [x] 4.4 Esc trong lúc kéo chỉ hủy kéo (kiểm tra trước các nhánh khác trong handler `escape` của `lib.rs`)
- [x] 4.5 Double-click (`PressEvent::clicks == 2`) trên strip: Auto-fit cột đó
- [x] 4.6 Sau khi độ rộng đổi, kẹp `scroll_x` nếu vượt `content_width − viewport`, còn lại giữ nguyên

## 5. Auto-fit All

- [x] 5.1 Lệnh Command Palette "Columns: Auto-fit All"
- [x] 5.2 Mục "Auto-fit all columns" trong menu chuột phải của Column Header (cả hai view)

## 6. Test headless

- [ ] 6.1 `tests/column_resize.rs` (nsh-testing): kéo tay nắm MODULE rồi thả → header và cell MODULE hẹp đi ở cả Main View và Bottom View; trong lúc kéo bounds của hàng không đổi (đã viết, chưa chạy)
- [ ] 6.2 Cùng file: Esc khi đang kéo giữ độ rộng cũ; kéo quá sàn dừng ở sàn; MESSAGE không có tay nắm (đã viết, chưa chạy)
- [ ] 6.3 Cùng file: double-click về Auto-fit; "Columns: Auto-fit All" đưa mọi cột về Auto (đã viết, chưa chạy)
- [ ] 6.4 Cùng file: độ rộng giữ khi tắt rồi bật cột, khác nhau giữa hai Log Space, ⌘Z không hoàn tác (đã viết, chưa chạy)
- [ ] 6.5 Mở rộng `tests/log_space_persistence.rs`: độ rộng đặt tay còn sau khi mở lại app (đã viết, chưa chạy)
- [ ] 6.6 Live: cột Auto rộng ra khi có giá trị dài hơn, không hẹp lại sau Clear; cột đặt tay giữ nguyên (thêm vào test Live có sẵn hoặc `column_resize.rs` qua `FakeRemote`) (đã viết, chưa chạy)
- [ ] 6.7 Theo mẫu `tests/row_redraws.rs`: thả tay nắm chỉ vẽ lại các hàng đang mount và không đọc lại dòng nào (đã viết, chưa chạy)

## 7. Hiệu năng

- [ ] 7.1 Đo thời gian frame lúc thả tay nắm và lúc Auto-fit với file khoảng 1 triệu dòng, so với baseline big-file; ghi số đo vào `design.md`
- [ ] 7.2 Nếu vượt ngân sách frame trên WARP: chuyển độ rộng cell sang bind style chỉ cho lúc áp dụng (Risk trong design), đo lại

## 8. Tài liệu

- [x] 8.1 Cập nhật mục Column Resize Handle và Dynamic Column Width trong `CONTEXT.md`: vạch dẫn và thả mới đặt, Esc hủy, cột Auto chỉ lớn dần, Manual theo tỉ lệ cỡ chữ, Auto-fit All, không fit vào cửa sổ
- [x] 8.2 Ghi chú vào ADR-0003 (hoặc ADR mới) cho quyết định vạch dẫn thay cho resize real-time
