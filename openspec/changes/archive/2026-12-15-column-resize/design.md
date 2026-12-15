## Context

Độ rộng cột của log_nsh hôm nay chỉ có một nguồn: effect trong `lib.rs` gọi `grid::col_widths(w)` (độ dài lớn nhất đếm lúc index × độ rộng ký tự, không nhỏ hơn tên cột) rồi ghi vào `w.widths: Signal<ColWidths>`. Mọi hàng Main View (`grid.rs` `parsed_row`), header (`column_header`), hàng Bottom View (`focus_pane.rs`), `content_width` và `col_rules` đọc signal này. Danh sách hàng là `nsh_core::element::list` ảo hóa: mỗi hàng đang mount là một `dynamic(...)` riêng, đọc dữ liệu từ `Cache` khối dòng. Log Space giữ trạng thái cột trong `state::Cols` (công tắc cột), được lưu cùng Log Space.

`log_core::column::ColumnLayoutState` (từ thời gpui) có `widths`/`min_widths`/`fitted_font`, nhưng log_nsh không dùng; change này không hồi sinh nó.

Ràng buộc: máy người dùng là Windows 11 Cloud PC không có GPU (WARP), nên mỗi frame phải rẻ; cột luôn thẳng hàng (mỗi cell một view rộng cố định); MESSAGE không bao giờ bị cắt.

## Goals / Non-Goals

**Goals:**
- Column Resize Handle ở header của cả hai view, kéo có vạch dẫn, thả mới đặt độ rộng, Esc hủy.
- Auto-fit một cột (double-click) và mọi cột (palette, menu header).
- Độ rộng đặt tay nhớ theo Log Space, chung cho hai view, theo cỡ chữ.
- Chi phí đổi độ rộng theo số hàng đang hiện, không theo số dòng.

**Non-Goals:**
- Đổi độ rộng real-time trong lúc kéo.
- Chế độ ép mọi cột vừa bề ngang cửa sổ.
- Kéo để đổi thứ tự cột, ghim cột.
- Hoàn tác bằng ⌘Z.
- Thay đổi log_core hay Index Cache.

## Decisions

### 1. Độ rộng = Manual nếu có, còn lại Auto đã "chốt"
`Cols` của Log Space có thêm `widths: BTreeMap<String, ManualWidth>` theo khóa cột (`ViewCol::key()`: `time`, `level`, `module`, `source`, tên field), với `ManualWidth { px: f32, font: f32 }` (cỡ chữ lúc đặt). Cùng chỗ với công tắc cột nên được lưu, đổi Log Space và giữ khi cột ẩn mà không cần đường lưu mới. `SavedCols` nhận `#[serde(default)]` để file cũ vẫn đọc được.

Độ rộng hiển thị của cột `c`:
```
manual(c) = widths[c].px × (font_now / widths[c].font)
auto(c)   = max(auto_seen(c), fit(max_chars(c), header(c)))
shown(c)  = max(FLOOR, manual(c) nếu có, ngược lại auto(c))
```
`auto_seen` là độ rộng Auto lớn nhất đã hiện cho cột đó trong Log Space đang mở (giữ trong bộ nhớ, không lưu), để cột Auto chỉ lớn dần: Clear hay bớt file làm `max_chars` nhỏ đi nhưng cột không hẹp lại. Auto-fit (double-click, Auto-fit All) xóa `widths[c]` và đặt lại `auto_seen[c] = fit(...)` hiện tại. Đổi cỡ chữ đặt lại `auto_seen` (tính theo cỡ mới).

*Thay thế đã cân nhắc:* lưu độ rộng theo số ký tự thay vì px+font. Bỏ vì độ rộng kéo tay không phải số nguyên ký tự, và header dùng font khác font hàng.

### 2. Kéo: vạch dẫn phủ trên view, thả mới ghi
Tay nắm là một strip `absolute` ở cạnh phải mỗi header cell (trừ MESSAGE), con trỏ `ColResize`, theo mẫu `bottom::dnd::splitter`. `on_touch`:
- Start: ghi `resize: Signal<Option<Resize { key, start_w, x0, view }>>` và `guide_x`.
- Move: chỉ đổi `guide_x` (kẹp ở `start_x + FLOOR`). Vạch dẫn là một view `absolute` duy nhất phủ trên view đang kéo, `pointer_events: None`, với `.left(move || px(guide_x))` và nhãn độ rộng; giống `col_rules` nên chỉ là đổi style một view. Lớp phủ toàn cửa sổ giữ con trỏ col-resize khi chuột ra khỏi strip (như `grab-cursor`).
- End: ghi `Cols.widths[key]` một lần → `w.widths` đổi một lần → các hàng đang mount dựng lại một lần.
- Cancel / Esc: xóa `resize`, không ghi. Handler `escape` trong `lib.rs` kiểm tra `resize` trước các nhánh khác.
- `PressEvent::clicks == 2` trên strip: Auto-fit cột đó (như splitter của Bottom View).

*Thay thế đã cân nhắc:* (A) set `w.widths` mỗi lần di chuột: mỗi move dựng lại khoảng 50 hàng × 2 view, có thể giật trên WARP. (C) bind độ rộng từng cell reactive: mượt nhưng tăng số bind trên mỗi hàng (bind là nghi phạm giật khi kéo thanh cuộn, nss/11). Người dùng chốt B: không ai cần xem real-time.

### 3. Gộp các lần cột Auto lớn ra theo frame
Effect hiện chạy mỗi khi `w.file` đổi (mỗi batch Live, mỗi bước index dần) và set `w.widths` mỗi khi có thay đổi. Đổi thành: effect tính `ColWidths` mới; nếu khác, ghi vào một ô chờ và hẹn một lần áp dụng ở frame kế tiếp (nếu đã hẹn rồi thì chỉ thay giá trị chờ). Một thay đổi do người dùng (thả chuột, Auto-fit, đổi cỡ chữ) áp dụng ngay. Số lần cột Auto lớn ra vốn có giới hạn (bằng độ dài giá trị dài nhất), nên gộp theo frame là đủ; không cần làm tròn bước.

### 4. "…" và sàn
`cell()` thêm `.truncate()` (đã dùng ở tab bar, palette). Tên cột ở header cũng `.truncate()`. `FLOOR = 40.0` là hằng số chung trong `grid.rs`; Auto-fit vẫn không nhỏ hơn tên cột (`header_width`), còn độ rộng đặt tay chỉ không nhỏ hơn sàn. `message_cell` giữ nguyên, không truncate.

### 5. Cuộn khi độ rộng đổi
Độ rộng cột không đổi chiều cao hàng, nên list không đo lại và cuộn dọc không đổi. Cuộn ngang: `content_width` đổi theo; sau khi áp dụng, nếu `scroll_x > content_width − viewport` thì kẹp lại, còn lại giữ nguyên. Tay nắm vừa kéo nằm trong tầm nhìn nên cột vừa đổi vẫn ở dưới chuột.

### 6. Auto-fit All
Lệnh palette "Columns: Auto-fit All" (đăng ký cùng registry với các lệnh Columns khác) và mục "Auto-fit all columns" trong menu chuột phải của `column_header`: xóa mọi `Cols.widths` của Log Space đang hiện và đặt lại `auto_seen`.

## Risks / Trade-offs

- [Lúc thả chuột dựng lại khoảng 100 hàng (hai view) trong một frame có thể chậm trên WARP] → Đo trên file khoảng 1 triệu dòng (task riêng); nếu vượt ngân sách frame, chuyển riêng độ rộng cell sang bind style (C) chỉ cho lúc áp dụng, không đổi hành vi.
- [`auto_seen` không được lưu nên sau khi mở lại app, cột Auto có thể hẹp hơn lúc trước nếu dữ liệu đã bị Clear] → Chấp nhận: mở lại là tính lại từ dữ liệu đang có; quy tắc "không co lại" chỉ áp dụng trong một lần mở.
- [Kéo ở Bottom View khi nó hẹp, vạch dẫn bị cắt] → Vạch dẫn phủ trong view đang kéo; độ rộng vẫn đặt đúng.
- [Strip tay nắm chồng lên vùng right-click của header] → Strip hẹp (như `SPLITTER_W`) và nằm đè lên đường kẻ cột, header vẫn còn chỗ để right-click.
- [Esc đang dùng cho nhiều việc] → Kéo đang diễn ra thì Esc chỉ hủy kéo.

## Migration Plan

Không cần migration: `Cols.widths` mặc định rỗng (mọi cột Auto như hôm nay). Rollback bằng cách bỏ trường; file đã lưu có trường thừa vẫn đọc được nhờ serde bỏ qua.

## Open Questions

- Nhãn độ rộng cạnh vạch dẫn hiện px hay số ký tự? Mặc định px; đổi được mà không ảnh hưởng spec.

## Số đo (task 7.1, 2026-12-15)

`crates/log_nsh/tests/column_resize_cost.rs` (ignored, chạy tay, `--release --features testing`): engine headless, thời gian từng commit của engine (`nsh::perf`) và số mount item, mỗi hành động lặp 6 lần, Main View và Bottom View cùng liệt kê toàn bộ file. macOS, chưa phải WARP.

| Hành động (mỗi lần) | 3.000 dòng | 1.000.000 dòng (64 MB) |
|---|---|---|
| Chọn hàng khác (mốc) | 1,63 ms, 91 item | 1,17 ms, 91 item |
| Thả tay nắm ở Main View | 6,91 ms, 758 item | 5,57 ms, 758 item |
| Thả tay nắm ở Bottom View | 6,37 ms, 758 item | 5,38 ms, 758 item |
| Auto-fit (double-click) | 5,05 ms, 461 item | 5,01 ms, 470 item |

- Chi phí không đổi theo số dòng (3.000 → 1.000.000): đúng yêu cầu "tốn công theo số hàng đang hiện".
- Commit lớn nhất 11,1 ms (Bottom View, 1 lần); còn lại dưới 8,3 ms. Một lần thả tay nắm dựng lại cả cửa sổ danh sách (khoảng 115 hàng Main View, khoảng 28 hàng Bottom View), không hàng nào của phần còn lại của file.
- Chưa đo: main thread áp dụng và vẽ batch trên WARP của Cloud PC. Cần chạy app ở đó với `NSH_FPS=1` và kéo một tay nắm. Task 7.2 (bind style cho lúc áp dụng) chỉ làm nếu số đo đó vượt ngân sách.
