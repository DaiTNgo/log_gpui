## Context

Kéo thả nhóm trong Bottom View đang chạy trên drag and drop của nsh 0.10.0 (commit `ff5e5987`):

- Nguồn kéo: icon chỗ đặt `place_btn` (`view.rs`), mang `DragValue::new(FpTab)` và một `drag_preview` (nhãn tên nhóm).
- Điểm thả: cả Bottom View (`view_ref`), với `can_drop` nhận `FpTab` và `on_drop` → `drop_group` → `apply_drop_layout` (`dnd.rs`). `apply_drop_layout` vừa quyết định vừa ghi `layout`.
- Hình học: `measure_view` đo `shown_at`, `part_at`, `center_at` và `group_at` theo `meas_gen`, đơn vị là điểm trong cửa sổ.

Đọc mã nsh-core 0.10.0 (`core/drag.rs`) thấy mấy điểm sau:

- Điểm thả nhận `onDragEnter`, `onDragOver` (vị trí trong điểm thả kèm kích thước, báo khi chuột di chuyển và khi tick khoảng 16ms), `onDragLeave` (cả khi Esc hoặc khi cú kéo kết thúc mà không thả) và `onDrop`.
- Mỗi lần di chuyển và mỗi tick, nsh tìm lại điểm thả theo layout mới nhất.
- **Nguồn kéo bị gỡ ra (`drag_released`) thì cú kéo kết thúc**, và preview (một overlay nằm trong nguồn) mất theo. Phần thân Bottom View là `dynamic(move || sides(w) …)`, nên đổi `layout` trong lúc kéo sẽ dựng lại `place_btn` và ngắt cú kéo.
- Chưa thấy API translate hay transform cho view. Có `.relative()` cùng các inset `left`/`top`, và có `animate_layout`.

Ràng buộc: người dùng chạy trên Cloud PC không có GPU (WARP), nên không được làm gì tốn kém ở mỗi frame.

## Goals / Non-Goals

**Goals:**
- Báo trước trong lúc kéo đúng chỗ nhóm sẽ rơi: tab trượt trên hàng tab, lớp phủ kèm "Move here" trong thân.
- Phần báo trước và phần chốt dùng chung một logic, để không bao giờ lệch nhau.
- Trong suốt cú kéo không gỡ hay dựng lại node nguồn kéo.
- Logic quyết định là một hàm thuần, test được mà không cần dựng UI.

**Non-Goals:**
- Không đổi nguồn kéo. Vẫn là icon chỗ đặt, không kéo trên tab.
- Không đổi bố cục thật trong lúc kéo (không làm live relayout).
- Không thêm vùng chia trên/dưới. Bottom View chỉ chia ngang.
- Không kéo nhóm ra cửa sổ khác (New Window vẫn đi qua menu chỗ đặt).
- Không sửa nsh.

## Decisions

### 1. Tách `apply_drop_layout` thành `decide` + `apply`

```
 DropGeom { shown, center, parts[4], groups[4], layout, present[4] }   ← chụp lại từ signal
        │
        ▼
 decide(k, x, y, &geom) -> Option<DropPlan>      (thuần, không đụng signal)
        │
        ├── on_drag_over ──▶ b.plan.set(plan)  ──▶ lớp phủ + offset hàng tab
        └── on_drop ──────▶ apply(w, plan)     ──▶ layout.update + tab.set + focus_part + share_widths
```

`DropPlan` liệt kê đúng các nhánh mà solver đang có:
`Reorder { k, before: FpTab | End }`, `Detach { k, side, target }`, `MergeToTab { k, target }`, `MergeSideIntoTab { o, anchor }`, `MergeBoth { o, k, after }`, `SwapSides { k, o, after }` và `FlipForAnchor { o }`. Mỗi plan kèm `zone: Rect`, là vùng lớp phủ tô (riêng `Reorder` thì không có lớp phủ).

Hàm `layout.*` (`detach_to_side`, `merge_to_tab`, …) đã là hàm thuần trên `Layout`, nên `apply` chỉ gọi lại chúng.

*Phương án khác:* tính lớp phủ bằng một hàm riêng, chạy song song với solver hiện có. Không chọn, vì hai logic sẽ lệch nhau theo thời gian.

### 2. Vùng chết giữa thân cột Tab

Khi nhóm Tab ở trong thân (`y > rail_bottom`), chỉ dải mép tách được: `x < center.x + EDGE` thì sang Left, `x > center.x + center.w − EDGE` thì sang Right. `EDGE = max(80pt, 25% center.w)` (sẽ tinh chỉnh khi thử tay). Phần giữa trả `None`, nên không có lớp phủ và thả xuống không đổi gì. Như vậy giống video, và tránh tình trạng người dùng định thả "về chỗ cũ" lại bị tách cột.

Vùng tô của `Detach`: nửa trái hoặc nửa phải của `center`, đúng chỗ cột mới gần đúng sẽ chiếm sau `share_widths`.

*Phương án khác:* giữ quy tắc chia đôi thân, không có vùng chết. Không chọn, vì có lớp phủ mà mọi điểm đều đổi bố cục thì lớp phủ không bao giờ tắt, và mất luôn cách thả mà không đổi gì.

### 3. Lớp phủ: một view `absolute` anh em, ngoài `dynamic()`

Lớp phủ là con trực tiếp của Bottom View (cùng cấp với splitter), luôn được mount và ẩn hoặc hiện theo `b.plan`. Vị trí của nó là `zone` đổi sang toạ độ của Bottom View (`zone − shown_at`). Nó có `pointer_events(None)` để không chặn hit-test. Viền 2pt `pal::ACCENT`, nền accent alpha thấp, nhãn "Move here" ở giữa dạng pill accent.

Vì nằm ngoài `dynamic()`, việc đổi `b.plan` chỉ cập nhật style của lớp phủ, không dựng lại thân, nên `place_btn` vẫn còn nguyên.

### 4. Hàng tab: offset hiển thị, `order` chỉ đổi khi thả

Khi plan là `Reorder`, ta tính `slot_dx[k]` cho từng group box có mặt trên hàng tab:
- Nhóm đang kéo nhảy tới chỗ đích, tức `dx` bằng tổng độ rộng (cộng `sp::MD`) của các nhóm nó vượt qua, có dấu.
- Các nhóm bị vượt qua dịch ngược lại một khoảng bằng độ rộng nhóm đang kéo cộng `sp::MD`.

Group box có `.relative().left(move || px(b.rail_dx.with(|a| a[idx(k)])))`. Signal này chỉ được đọc trong closure style, **không** được đọc trong thân `dynamic()`. Thả xuống thì `apply` gọi `swap_order` hoặc chèn vào `order`, sau đó đặt `rail_dx` về 0 trong cùng một lượt cập nhật, để hàng tab không bị nháy.

Nhóm đang kéo nhảy theo chỗ (snap), không chạy liền theo con trỏ. Lý do là nhãn `drag_preview` đã đi theo con trỏ rồi, nếu thêm một khung nữa đi theo thì sẽ thành hai bóng.

*Phương án khác:* đổi `order` ngay trong lúc kéo. Không chọn, vì như vậy sẽ dựng lại `place_btn` và ngắt cú kéo (xem Context). Một phương án khác nữa là dùng list có key để giữ node. Phương án này chỉ áp dụng được cho hàng tab, vẫn hỏng khi đổi giữa Tab và Left/Right, và cần kiểm tra cách nsh giữ node của list.

### 5. Vòng đời của state báo trước

- `on_drag_over` lấy `geom` bằng `get_untracked`, gọi `decide` rồi `b.plan.set(...)`. Chỉ set khi plan khác plan cũ, để không cập nhật thừa ở mỗi tick.
- `on_drag_leave` (rời Bottom View, Esc, hệ thống hủy): `b.plan.set(None)` và đặt `rail_dx` về 0. Không đụng tới `layout`.
- `on_drop` tính lại `decide` từ vị trí thả, không dùng `b.plan`, để tránh trường hợp plan cũ đã lỗi thời. Sau đó gọi `apply` nếu có plan, rồi xoá state báo trước.
- Hình học dùng phép đo đã có (`measure_view` khi bố cục đổi). Trong lúc kéo bố cục không đổi nên phép đo không bị lỗi thời. Không đo lại trong lúc kéo.

### 6. Esc

nsh tự hủy cú kéo khi nhấn Escape và báo `onDragLeave`. Vì bố cục chưa đổi nên "hoàn tác" chỉ là xoá state báo trước. Bỏ đường hoàn tác `layout` cũ, nếu còn sót lại.

### Kết quả spike (task 1.1)

`.relative().left(move || px(rail_dx[k]))` trên group box chạy được trên headless: layout đo được của các box dịch theo offset, các box bên cạnh không nhảy, và cú kéo vẫn còn (thả sau khi giữ vẫn chốt được), nên `place_btn` không bị dựng lại. Kiểm tra độ mượt trên WARP (task 1.2) vẫn cần chạy tay trên Cloud PC.

Hai điểm lệch so với bản thiết kế ở trên:
- `DropPlan` mang luôn `Layout` kết quả (tính bằng các hàm thuần `layout.*`), kèm `open`, `focus`, `share`, `zone`, `slot`. Không liệt kê từng nhánh thành variant riêng. `decide` trả `None` khi layout không đổi.
- Không có API style `data-dragging` từ Rust, nên nhóm đang kéo được theo dõi bằng signal `dragged` (set ở `on_drag_over`, xoá khi rời hoặc thả) để làm mờ icon chỗ đặt.

## Risks / Trade-offs

- [`.relative().left()` có thể không dịch được group box như translate, hoặc làm các khung bên cạnh nhảy layout] → Spike trước (task 1). Nếu không được thì dùng margin âm/dương theo cặp, hoặc vẽ một khung giả ở vị trí đích, khung thật làm mờ.
- [Cập nhật style ở mỗi tick 16ms trên WARP] → Chỉ set signal khi plan đổi, nên thực tế chỉ vài lần trong một cú kéo. Spike đo luôn trên Cloud PC.
- [`zone` lấy từ phép đo cũ, ví dụ khi cửa sổ đổi kích thước giữa lúc kéo] → Hiếm gặp. `on_drop` vẫn tính lại theo vị trí thả, nên cùng lắm lớp phủ lệch trong một khoảnh khắc.
- [Vùng chết đổi thói quen cũ "thả ở nửa thân thì tách"] → Spec ghi rõ. Lớp phủ cho người dùng thấy ngay chỗ nào sẽ tách.
- [Có node bị gỡ ngoài ý muốn trong lúc kéo, ví dụ `b.plan` vô tình bị đọc trong `dynamic()`] → Thêm test: sau một chuỗi `drag over` qua mọi vùng, cú kéo vẫn còn và `drop` vẫn chốt được.

## Open Questions

- Độ rộng `EDGE` cụ thể, chốt khi thử tay.
- Khi kéo một cột bên tới mép ngoài cùng của chính phía nó, có cần plan "chuyển lên đầu hay cuối phía đó" không, hay giữ nguyên các nhánh solver hiện có?
- Nhãn trên lớp phủ có nên nói rõ hành động không ("Move to Left", "Merge into tabs")? Video chỉ dùng một câu "Move here". Bản đầu tiên làm theo video.
