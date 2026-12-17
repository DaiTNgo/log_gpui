## Context

Change `bottom-view-columns` đặt Bottom View thành một dãy cột. Hiện nhóm được kéo bằng icon chỗ đặt (`place_btn`, [view.rs](../../../crates/log_nsh/src/bottom/view.rs)), qua drag and drop của nsh 0.10.0. Cách báo trước giữ nguyên quy tắc **không bao giờ dựng lại nguồn kéo trong lúc kéo**: mọi phần báo trước (`plan`, `rail_dx`, `dragged`) chỉ được đọc trong closure style hoặc trong view nằm ngoài `dynamic()`.

Hai sự thật về nsh (đã đọc trong `nsh-core-0.10.0/src/core/drag.rs` và `src/input.rs`) quyết định thiết kế:

```
 nhấn ──▶ pending   (nguồn kéo phải có drag_value NGAY lúc nhấn)
            ├─ chuột / trackpad / bút (desktop): đi ≥ 4pt ──▶ start_drag   (không cần giữ)
            └─ ngón tay (mobile): giữ ≥ LONG_PRESS rồi đi ──▶ start_drag
                                                       │
                                   preview của nsh chỉ có từ đây
```

1. Trên desktop không thể bắt buộc phải giữ trước khi kéo, và không thể gắn `drag_value` sau long press, vì `pending` chỉ được ghi lúc nhấn xuống.
2. Preview của nsh chỉ có sau `start_drag`. Để có hình ảnh ngay lúc long press, app phải tự vẽ.

Ngoài ra: khi đã có `onLongPress` thì lần nhả chuột sau đó không còn là press (`input.rs`: "the release is no press"). Lúc `start_drag`, nsh huỷ press của nguồn kéo, nên `onPressUp` được phát mà không có `onPress`.

## Goals / Non-Goals

**Goals:**
- Kéo nhóm bằng chính tab của nó, trên hàng tab của mọi cột.
- Long press trên tab hiện ngay proxy, làm mờ tab gốc và hiện mờ các dải mép. Proxy nối liền với preview của nsh khi con trỏ bắt đầu di chuyển.
- Con trỏ dạng bàn tay nắm trong lúc cầm và kéo.

**Non-Goals:**
- Sắp xếp lại từng Focus Tab hay từng danh sách Bookmarks trong nhóm.
- Bắt buộc phải giữ trước khi kéo bằng chuột (nsh không hỗ trợ).
- Kéo tab trong cửa sổ riêng của một nhóm, hay kéo chip của nhóm ở Window (kéo sang cửa sổ khác không thuộc API của nsh).
- Đổi các vùng thả, nhãn, hay cách chốt khi thả.

## Decisions

### Tab là nguồn kéo, giá trị là nhóm

Mỗi tab trong `tab_row` nhận `drag_value(DragValue::new(k))` và `drag_preview(drag_preview(k))`, với `k` là nhóm của tab. Phía nhận không đổi gì: Bottom View vẫn là bên nhận duy nhất, `decide` / `apply` giữ nguyên.

- Bấm nhanh vẫn mở tab, vì nsh bỏ `onPress` khi đã kéo quá 4pt.
- Chuột phải và nhấp đúp không bị ảnh hưởng, vì đó là các sự kiện khác.
- **Nút ×:** nsh lấy nguồn kéo là nguồn trong cùng nằm trên đường đi của con trỏ, nên nhấn trên × rồi di chuyển sẽ kéo cả tab. Để × không kéo, gán cho × một `drag_value` riêng (`NoDrag`) mà `can_drop` của Bottom View từ chối. Cú kéo đó không thả được vào đâu, nhưng vẫn huỷ press nên × không bị bấm nhầm.
- Phương án đã loại: chỉ vùng trống của group box là tay nắm. Vùng đó rất hẹp, nhất là khi nhóm có nhiều tab.

### Icon chỗ đặt chỉ còn là nút menu

`place_btn` bỏ `drag_value` / `drag_preview` / độ mờ khi kéo, giữ `on_press` mở menu. Như vậy chỉ còn một cách kéo, khỏi phải dạy người dùng hai cách.

### Proxy của long press do app vẽ, rồi trao lại cho nsh

Signal mới `lifted: Signal<Option<(FpTab, Point)>>`, với điểm tính theo toạ độ của Bottom View.

```
 on_long_press(e)   ──▶ lifted = Some(k, e.page_position − gốc Bottom View)
 on_press_up        ──▶ lifted = None      (nhả không di chuyển, HOẶC nsh vừa start_drag)
 drag_over lần đầu  ──▶ lifted = None      (phòng khi press_up đến sau drag_over)
 Esc / drag_left    ──▶ lifted = None
```

- Proxy là đúng view `drag_preview(k)`, đặt `absolute` với góc trên trái ở điểm nhấn, `pointer_events(None)`, trong cùng lớp vẽ với `drop_zone` (ngoài `dynamic()`). Preview của nsh cũng neo góc trên trái ở con trỏ, nên lúc trao lại hai hình trùng nhau và không thấy nhảy.
- Gốc của Bottom View lấy từ lần đo `view` có sẵn (`measure_view_gen`), không đo lại khi long press.
- `lifted` **không được đọc trong `dynamic()` của hàng tab**. Nếu bị đọc ở đó, long press sẽ dựng lại tab đang bị nhấn, và press cùng cú kéo sắp bắt đầu đều mất. Nó chỉ được đọc trong closure `opacity` của tab, trong lớp proxy và trong lớp dải mép.
- `long_press_delay(350.0)` trên tab, ngắn hơn mặc định ~500ms của nsh để có cảm giác "cầm lên" nhanh.
- Phương án đã loại: tự bắt đầu kéo từ long press bằng `on_touch`. Cách đó phải viết lại hit-testing và preview mà nsh đã làm sẵn.

### Tab gốc mờ khi được cầm hoặc đang kéo

Độ mờ của tab tính từ `lifted` và `dragged`: mọi tab của nhóm `k` mờ (`alpha::DISABLED`) khi `lifted.k == k` hoặc `dragged == Some(k)`. nsh không cho Rust style `data-dragging:`, nên vẫn cần signal.

Còn một chỗ hở đã biết: `dragged` tắt khi con trỏ rời Bottom View (`drag_left`), nên tab hết mờ trong lúc kéo ra ngoài. Chỉ ảnh hưởng hình ảnh.

### Dải mép mờ suốt từ lúc cầm tới lúc thả

Trong lớp `drop_zone`, khi `lifted` hoặc `dragged` là `Some`, vẽ mỗi cột hai dải mép bằng viền đứt màu `LINE`, không có nhãn, rộng `edge_band(w)` (cùng hàm `decide` dùng). Dải nào đang có lớp phủ "Split…" thì lớp phủ vẽ đè lên như bây giờ. Đây là cách thứ nhất của ticket 06. Lý do chọn: dải luôn khớp với vùng mà `decide` sẽ tính, vì dùng chung hàm.

### Con trỏ bàn tay nắm

Khi `lifted` hoặc `dragged` là `Some`, Bottom View đặt `cursor(Cursor::Grabbing)` theo signal (đọc trong closure, không dựng lại cây). Không phủ thêm view nào lên trên, vì như vậy sẽ chặn hit-test của nsh. Khi rê lên tab mà chưa cầm, tab giữ con trỏ như hiện nay, không đổi sang `Grab`: mỗi tab vừa là nút bấm vừa là tay nắm, và hiện `Grab` trên mọi tab sẽ làm người dùng tưởng bấm là kéo.

## Risks / Trade-offs

- **[Hàng tab dựng lại giữa cú kéo]** → nguồn kéo giờ nằm trong `dynamic()` của `tab_row`. Những thứ `tab_row` đọc (`arrangement`, `fp.tabs`, `fp.active`, `lists`, `list`, `focus_open`) đều không đổi trong lúc kéo; riêng `fp.tabs` có thể đổi nếu một Focus Tab bị thêm hay đóng từ chỗ khác. Phải có test kéo trên tab rồi `drag_and_hold` qua nhiều vùng. Phải kiểm tra trên Live Log Space, nơi dữ liệu đổi liên tục.
- **[Long press rồi nhả không mở tab]** → đây là hành vi của nsh (long press thì lần nhả không còn là press). Chấp nhận được: người dùng đã giữ lâu nghĩa là muốn cầm, không phải muốn bấm.
- **[press_up đến sau drag_over]** → thứ tự giữa hai sự kiện này chưa được kiểm chứng, nên `drag_over` cũng tắt `lifted`.
- **[Trên màn hình cảm ứng, proxy hiện trước khi nsh cho kéo]** → khớp với cách nsh vận hành: ngón tay phải long press rồi mới kéo được, nên proxy hiện đúng lúc kéo bắt đầu được phép.

## Open Questions

- 350ms có hợp không, hay để mặc định ~500ms của nsh? Sẽ chốt sau khi thử tay.

## Ghi chú khi làm

- Lớp con trỏ nắm (`bv-grabbing`) là một view phủ cả Bottom View, chỉ có khi `dragged` là `Some` (không có trong lúc cầm bằng long press, để không có view nào chen vào giữa lúc nhấn và lúc bắt đầu di chuyển). nsh tìm bên nhận theo khung của các bên nhận (`resolve_drag` → `drop_hit`), không theo view nằm dưới con trỏ, nên lớp phủ này không lấy gì của cú kéo. Khác với design ban đầu (đặt `cursor` lên chính Bottom View): con trỏ của view con (tab, nút, lưới) sẽ đè lên con trỏ của Bottom View.
- Độ mờ khi cầm hoặc kéo đặt trên cả group box chứ không trên từng tab: một chỗ, và khung mờ đứng ở chỗ nhóm sẽ vào khi các khung trượt.
- Ô đổi tên danh sách Bookmarks cũng mang `NoDrag`, như nút ×: bôi chọn chữ trong ô không được biến thành kéo nhóm.
- Trên file tĩnh, Terminal (vắng mặt) vẫn giữ chỗ ở cột của nó; một cột chỉ chứa nhóm vắng mặt thì không được vẽ, nên id `bv-col-{c}` có thể bắt đầu từ 1. Đây là hành vi của `bottom-view-columns`, test cuối đã ghi chú.
