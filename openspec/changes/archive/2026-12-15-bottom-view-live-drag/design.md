## Context

Bottom View (`crates/log_nsh/src/bottom/`) hiện chia thành ba phần: `layout.rs` (`Layout`, `FpTab`, `Place`, đọc/ghi `bottom_view.tsv`), `dnd.rs` (tay nắm `⋮⋮`, lớp phủ `drop_hint`, và các thanh kéo `splitter`), và `view.rs` (`tab_row`, `group_box`, `split_bar`, `bottom_view`, `windows`).

Ba hạn chế kiến trúc hiện tại:
1. `tab_row` lặp cứng qua hằng `KINDS = [Focus, Bookmarks, Terminal, Inspector]`, trong khi `Layout.order` chỉ có hiệu lực với các phần ở `Place::Left` / `Place::Right`. Người dùng không thể đổi thứ tự các khung nhóm trên hàng tab.
2. Khung nhóm (`group_box`) trong `tab_row` không có cơ chế kéo; chỉ phần đã tách sang `Left`/`Right` mới mọc thêm nút `grip` (`⋮⋮`) ở đầu `split_bar`, làm hình dáng khung ở hai nơi lệch nhau.
3. Kéo `grip` chỉ cập nhật tọa độ con trỏ để vẽ lớp phủ `drop_hint` (`panel-drop-*`), giữ nguyên bố cục cũ cho đến `TouchPhase::End` mới gọi `drop_on`.

Ràng buộc hệ thống: chạy mượt 60fps cả trên Cloud PC không GPU (WARP), dùng hệ màu động của theme (`pal::*`), không xô lệch hàng tab khi hover, và không ghi file cấu hình liên tục trên từng sự kiện chuột di chuyển.

## Goals / Non-Goals

**Goals:**
- Cho phép nhấn giữ (`~200ms`) hoặc kéo trực tiếp (`> 8pt`) trên bất kỳ khung nhóm nào (cả trên hàng tab lẫn ở cột `Left`/`Right`) để sắp xếp và chia cột.
- Thực hiện **live relayout** ngay trong `TouchPhase::Move`: đổi thứ tự khung trên hàng tab, tách sang `Left`/`Right`, hoán đổi cột, và gộp về hàng tab trực tiếp dưới con trỏ mà không bị rung/nhấp nháy ở ranh giới.
- Đồng nhất `Layout.order` cho cả hàng tab và các cột hai bên; bỏ icon `⋮⋮` rời và bỏ lớp phủ `drop_hint`.
- Hỗ trợ hoàn tác tức thì bằng `Esc` về bố cục trước khi kéo, và chỉ ghi `bottom_view.tsv` khi kết thúc thao tác kéo.

**Non-Goals:**
- Không kéo để sắp xếp các tab con *bên trong* một nhóm (ví dụ giữa `Focus 1` và `Focus 2`, hay giữa `Bookmarks` và `Bookmarks 2`) — đơn vị kéo là cả khung nhóm (`FpTab`).
- Không kéo thả để tách ra cửa sổ hệ điều hành riêng (`Place::Window`) — thao tác này vẫn đi qua icon chỗ đặt `[⌜⌝]`, menu chuột phải hoặc Command Palette.
- Không cho phép nhiều nhóm gộp chung tab bên trong một cột `Left` hay `Right` độc lập ngoài cột `Place::Tab` chính (giữ nguyên mô hình dữ liệu phẳng `places: [Place; 4]` + `order: [FpTab; 4]`).

## Decisions

### 1. Dùng `Layout.order` làm thứ tự chuẩn duy nhất trên toàn Bottom View
- `tab_row` (cũng như `fix_open` và `hide` khi chọn nhóm kế tiếp) sẽ duyệt theo `l.order` thay vì `KINDS`.
- Các chip `own window` cuối hàng tab cũng duyệt theo `l.order`.
- `bottom_view.tsv` đã lưu sẵn dòng `order\t...` với đầy đủ 4 khóa nhóm, nên không cần thêm trường mới và tương thích ngược hoàn toàn với file cấu hình cũ (`Layout::default().order == KINDS`).
- *Phương án đã xét:* tách `tab_order` và `side_order` riêng — bỏ vì gây khó hiểu khi một nhóm tách ra rồi gộp lại hàng tab mà thứ tự không khớp vị trí vừa kéo.

### 2. Máy trạng thái kích hoạt kép trên `group_box` (`Pending` → `Dragging`)
- Gắn xử lý chạm lên phần đầu/tab của `group_box` (không bọc lên vùng `actions` chứa `+`, `Copy`, `⋯`, `Pretty`, `[⌜⌝]`, cũng không bắt khi `w.bottom.renaming.get().is_some()` hoặc khi bấm vào nút đóng tab `×`).
- Ba trạng thái trong signal kéo:
  - `Idle`: bình thường.
  - `Pending { group, x0, y0, token }`: vào khi `TouchPhase::Start`. Khởi chạy `set_timeout(200ms)` gắn với `token`. Nếu người dùng thả chuột trước `200ms` và di chuyển `< 8pt`, hủy `Pending` để `on_press` / nhấp đúp đổi tên chạy bình thường.
  - `Dragging { group, x, y, snapshot }`: kích hoạt ngay khi **(a)** timer `200ms` nổ mà vẫn đang `Pending` cùng `token`, **hoặc (b)** `TouchPhase::Move` vượt ngưỡng `DRAG_SLOP = 8.0` pt. Khi vào `Dragging`, lưu `snapshot: Layout` ban đầu, bật cờ `dragged = true` để nuốt sự kiện `on_press` phát sinh lúc nhả chuột, mở lớp phủ con trỏ `Cursor::Grabbing` toàn cửa sổ và đăng ký phím `Escape`.
- *Phương án đã xét:* chỉ dùng long-press thuần (bắt buộc giữ yên `200ms`, hễ nhích chuột sớm là hủy) — bỏ vì trên desktop người dùng thường nhấn và vẩy chuột kéo đi ngay trên thanh tab; kết hợp `200ms` + `8pt` vừa có phản hồi "nhấc khung" khi giữ yên, vừa ăn ngay khi kéo dứt khoát.

### 3. Bản đồ vùng kéo Hướng A+ và chống rung (Hysteresis + Generation Guard)

```
┌─ Bottom View (bv) ────────────────────────────────────────────────────────┐
│ ◄─ Mép ─► │   ĐƯỜNG RAY TAB (y ≤ bv.y + ROW_H + 16)    │ ◄─── Mép Phải ──►│
│   Trái    │   [Group A]   ⇄   [Group B]   ⇄   ...      │   (~20% bv.w)    │
│  (~72pt)  ├────────────────────────────────────────────┤                  │
│           │          THÂN CỘT TAB (inset 40pt)         │                  │
│   LEFT    │         (Gộp cột bên về lại Tab)           │      RIGHT       │
└───────────┴────────────────────────────────────────────┴──────────────────┘
```

- **Đo hình học có kiểm soát thế hệ (`meas_gen: u32`):**
  - Ngoài `view_ref`, `part_refs: [ElementRef; 4]` và `center_ref`, thêm `group_refs: [ElementRef; 4]` cho từng `group_box` trong `tab_row`.
  - Vì `ElementRef::measure().await` là bất đồng bộ (chờ frame layout tiếp theo), mỗi lần live relayout đổi `Layout`, ta tăng `meas_gen`, khóa tạm việc đánh giá đảo chiều trong lúc chờ `measure_view` của `meas_gen` mới hoàn tất. Nhờ vậy sự kiện `TouchPhase::Move` đến ở vài mili-giây kế tiếp không bao giờ đọc nhầm `Rect` cũ trước khi swap rồi đảo ngược lại.
- **Quy tắc chuyển trạng thái theo vị trí con trỏ `(x, y)` (chỉ xét khi `y` nằm trong dải mở rộng `[bv.y - 24 .. bv.y + bv.h + 24]`):**
  1. **Đường ray Tab (`in_rail`):** `y <= bv.y + ROW_H + 16.0` và `center_at` đang hiện, `x` nằm trong phạm vi ngang của cột `center_at` (trừ vùng bứt mép ngoài dưới đây).
     - Nếu nhóm đang kéo `k` đã ở `Place::Tab`: so `x` với tâm (`mid_x`) của các `group_box` khác trong `tab_row` — vượt qua `mid_x` của khung lân cận thì hoán đổi vị trí của `k` qua khung đó trong `Layout.order`.
     - Nếu `k` đang ở `Place::Left` / `Place::Right`: đi vào Đường ray Tab của `center_at` (với biên đệm `16pt` từ mép cột `center_at`) sẽ chuyển `k` về `Place::Tab`, chèn vào khe giữa các `group_box` ứng với `x`, đặt `tab = k` và gọi `share_widths`.
  2. **Bứt mép từ `Place::Tab` sang `Left` / `Right` (khi `Tab` có từ 2 nhóm có mặt trở lên):**
     - **Sang `Left`:** chưa có cột `Left` nào, và (`(y > rail_bottom && x < bv.x + bv.w * 0.25)` **hoặc** `(in_rail && k đang đứng đầu hàng tab && x < bv.x + 72.0)`).
     - **Sang `Right`:** chưa có cột `Right` nào, và (`(y > rail_bottom && x > bv.x + bv.w * 0.75)` **hoặc** `(in_rail && x > bv.x + bv.w - right_strip)` với `right_strip = (bv.w * 0.20).clamp(140.0, 260.0)`, miễn là `x` đã vượt qua mép phải của khung tab cuối cùng ít nhất `32pt`).
     - Khi đã có sẵn cột ở `Left` (hoặc `Right`), kéo `k` từ `Tab` vượt qua 50% tâm (`mid_x`) của cột `Left`/`Right` đó sẽ tách `k` sang vế đó ngay trước/sau cột đó và gọi `share_widths`.
  3. **Gộp từ `Left`/`Right` về thân `Tab` (ngoài Đường ray Tab):**
     - Khi `y > rail_bottom` và `center_at` hiện: chỉ gộp `k` về `Place::Tab` khi `x` đi sâu vào bên trong `center_at` quá ngưỡng hysteresis `MERGE_INSET = 40.0` pt (`center.x + 40.0 <= x <= center.x + center.w - 40.0`). Khoảng đệm `40pt` đảm bảo ngay sau khi tách cột và `share_widths` co giãn biên cột, con trỏ đứng gần biên không bị kéo giật ngược về `Tab`.
  4. **Hoán đổi giữa các cột & Bất biến "Neo cột Tab":**
     - Khi `k` đang ở `Left` hoặc `Right` và `x` vượt qua `mid_x` của một cột bên `o` khác: cập nhật `Layout.order` (và `Place` của `k` nếu `o` ở vế bên kia) để `k` đứng sang phía bên kia của `o`. Nếu `k` từ `Left` vượt hẳn qua vùng cột `Tab` sang vùng bên phải (hoặc ngược lại) mà không dừng trong `Tab`, chuyển `k` sang vế đối diện.
     - **Bất biến Neo cột Tab khi kéo:** Khi `k` là nhóm *duy nhất* có mặt trong `Place::Tab`, kéo `k` không bao giờ làm `Place::Tab` rỗng:
       - Nếu không có cột bên nào: `k` giữ nguyên ở `Place::Tab`.
       - Nếu có cột bên `o` và con trỏ vượt qua `mid_x` của `o`: thay vì biến `k` thành `Left`/`Right`, hệ thống đảo vế của `o` qua phía đối diện `k` (`Right` → cuối `Left` khi `k` kéo sang phải qua `o`; `Left` → đầu `Right` khi `k` kéo sang trái qua `o`). Trên màn hình hai cột `[k] | [o]` lập tức đổi chỗ thành `[o] | [k]`, đồng thời `Place::Tab` luôn còn ít nhất 1 nhóm làm điểm neo để người dùng gộp các cột khác về sau này.
     - *(Trường hợp dự phòng khi mọi nhóm đều đã ở `Left`/`Right` do chọn từ menu chỗ đặt trước đó, `center == false`):* nếu kéo một cột đè vào dải thanh tab (`y <= bv.y + ROW_H + 16`) ở vùng giữa `[o.x + o.w * 0.25 .. o.x + o.w * 0.75]` của cột `o` khác, cả hai (hoặc nhóm đang kéo) chuyển về `Place::Tab` để khôi phục hàng tab chung.

### 4. Phản hồi thị giác đồng nhất & Bỏ `⋮⋮` / `drop_hint`
- Bỏ `grip` (`⋮⋮`) khỏi `split_bar` và xóa `drop_hint` khỏi cây giao diện chính (hoặc thay bằng lớp phủ con trỏ khi kéo nhóm, gom chung với `grab_cursor`).
- Khi `Dragging` đang giữ nhóm `k`: khung `group_box` của `k` đổi màu viền sang `pal::ACCENT` (dày rõ hoặc kèm nền nhấn nhẹ, có `test_id` `bv-dragging-<id>` để kiểm thử headless nhận diện trạng thái đã nhấc nhóm).

### 5. Hoãn ghi đĩa & Hoàn tác bằng `Esc`
- Effect lưu `bottom_view.tsv` trong `bottom/mod.rs` kiểm tra cả `w.bottom.grab.is_some()` lẫn trạng thái đang kéo nhóm (`w.bottom.drag` ở `Dragging`), chỉ ghi xuống đĩa khi chuyển về `Idle` ở `TouchPhase::End`.
- Khi đang `Dragging`, nhấn `Escape` hoặc nhận `TouchPhase::Cancel` sẽ đặt `w.bottom.layout.set(snapshot)` (cùng nhóm đang mở `tab` trước khi kéo) và kết thúc kéo mà không làm hỏng cấu hình đã lưu.

## Risks / Trade-offs

- **[Xung đột giữa click chuyển tab, double-click đổi tên Bookmarks và bắt đầu kéo]** → Click thường và double-click có khoảng di chuyển `< 8pt` và thời gian nhấn mỗi nhịp `< 200ms`; `Pending` không nuốt sự kiện cho tới khi thật sự chuyển sang `Dragging`, và khi `renaming` đang bật thì tắt bắt kéo trên tab đó.
- **[Đo `ElementRef::measure` trễ 1 frame sau khi live relayout khiến hit-test đọc `Rect` cũ]** → Dùng bộ đếm thế hệ `meas_gen`: sau mỗi lần đổi `Layout`, bỏ qua các bước hit-test tiếp theo cho tới khi lượt `measure_view` của thế hệ mới hoàn tất (chỉ mất ~1 frame 16ms, mắt người thấy chuyển động liên tục nhưng không bao giờ bị đảo ngược kép).
- **[Hàng tab hẹp khi có nhiều Focus Tab và danh sách Bookmarks khiến mép phải 20% đè lên khung tab cuối]** → Điều kiện bứt mép phải trên Đường ray Tab yêu cầu `x` vừa nằm trong `right_strip` vừa phải vượt qua mép phải của khung tab cuối cùng ít nhất `32pt`; nếu hàng tab kín hết chiều ngang, người dùng vẫn tách sang `Right` dễ dàng bằng cách kéo hơi chúc xuống vùng thân bên phải (`y > ROW_H + 16`).
- **[Các kiểm thử cũ trong `tests/bottom_view.rs` đang tìm `id:*-grip` và `id:panel-drop*`]** → Cập nhật test sang kịch bản mới (nhấn giữ / kéo trực tiếp trên khung nhóm, kiểm tra vị trí live trước khi `drop_held`, kiểm tra `Esc` hoàn tác) trong cùng change này.
