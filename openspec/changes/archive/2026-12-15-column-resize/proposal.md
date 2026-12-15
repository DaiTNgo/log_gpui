## Why

CONTEXT.md (Column Resize Handle, Dynamic Column Width, Auto-fit) và ADR-0003 đã chốt rằng người dùng đặt được độ rộng cột, nhưng log_nsh mới chỉ làm Auto-fit: `grid::col_widths` luôn tính lại độ rộng từ giá trị dài nhất, nên một cột có giá trị rất dài (MODULE là đường dẫn package sâu, một Field Column dài) chiếm chỗ của MESSAGE mà không cách nào thu lại.

## What Changes

- Mỗi Column Header (Main View và Bottom View), trừ MESSAGE, có một Column Resize Handle ở cạnh phải, con trỏ col-resize.
- Kéo tay nắm chỉ hiện một vạch dẫn dọc chạy theo chuột (kèm độ rộng sẽ đặt); header và các hàng đứng yên. Thả chuột thì độ rộng được đặt, một lần duy nhất. Esc khi đang kéo thì hủy.
- Double-click tay nắm đưa cột về Auto-fit. Lệnh Command Palette "Columns: Auto-fit All" và mục "Auto-fit all columns" trong menu chuột phải của Column Header đưa mọi cột về Auto-fit.
- Quy tắc độ rộng: sàn khoảng 40 px chỉ để còn chỗ bấm (tên cột ở header bị cắt bằng "…" nếu hẹp hơn); không có trần; cell hẹp hơn chữ kết thúc bằng "…"; MESSAGE không bao giờ bị cắt và không có tay nắm. Không có chế độ ép cả bảng vừa bề ngang cửa sổ.
- Auto-fit lấy độ dài lớn nhất đã đếm lúc index của cả Log Space (không quét dòng). Cột Auto chỉ lớn dần khi có giá trị dài hơn (Live, index dần), không tự co lại, kể cả sau Clear, cho tới lần Auto-fit kế tiếp. Cột đặt bằng tay giữ nguyên khi có giá trị dài hơn.
- Đổi Text Size hoặc Density: cột Auto tính lại; cột đặt bằng tay đổi theo tỉ lệ cỡ chữ.
- Một độ rộng cho mỗi cột, chung cho Main View và Bottom View; nhớ theo từng Log Space, qua lần mở lại app và trong lúc cột bị ẩn. ⌘Z không hoàn tác việc đổi độ rộng.
- Hiệu năng với hàng triệu dòng: chỉ các hàng đang mount dựng lại khi độ rộng đổi; các lần cột Auto lớn ra được gộp, tối đa một lần mỗi frame; vị trí cuộn ngang giữ nguyên, chỉ bị kẹp khi nội dung hẹp lại.

## Capabilities

### New Capabilities
- `column-resize`: Column Resize Handle, vạch dẫn khi kéo, Auto-fit (một cột, mọi cột), quy tắc sàn/trần/"…", cột Auto chỉ lớn dần, độ rộng theo cỡ chữ, nhớ độ rộng theo Log Space, cập nhật mượt khi có rất nhiều dòng.

### Modified Capabilities
<!-- Không có: column-visibility giữ nguyên yêu cầu; việc giữ độ rộng khi cột ẩn nằm trong column-resize. -->

## Impact

- `crates/log_nsh/src/grid.rs`: `ColWidths`, `col_widths` (thêm lớp độ rộng đặt bằng tay, cột Auto chỉ lớn dần), `column_header` (tay nắm, menu), `cell` ("…" khi hẹp), `content_width`.
- `crates/log_nsh/src/lib.rs`: effect tính `w.widths` (gộp theo frame).
- `crates/log_nsh/src/focus_pane.rs`: header của Bottom View có tay nắm.
- `crates/log_nsh/src/state.rs`: `Cols` của Log Space giữ độ rộng đặt bằng tay và được lưu cùng nó.
- `crates/log_nsh/src/bottom/dnd.rs`: dùng lại cách giữ chuột của `splitter`/`Grab` và lớp phủ con trỏ.
- Command Palette: lệnh "Columns: Auto-fit All".
- Không đụng tới log_core (Index Cache đã có `max_chars`).
