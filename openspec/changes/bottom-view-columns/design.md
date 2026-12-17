## Context

Mô hình hiện tại (`bottom/layout.rs`): `Layout { places: [Place; 4], order: [FpTab; 4], widths: [f32; 4], open, bottom_h, left_w, right_w }`, với `Place` là `Tab | Left | Right | Window`.

- Chỉ hàng tab (`Place::Tab`) chứa được nhiều nhóm.
- Mỗi phần ở Left hay Right là một island riêng, có `split_bar` và độ rộng riêng.
- `decide` (`bottom/dnd.rs`, từ change `bottom-view-drop-preview`) có bảy nhánh. Hai nhánh tồn tại chỉ vì mô hình này: "neo cột Tab" (`flip_side_for_anchor`) và "không còn cột giữa thì gộp cả hai".

Bản báo trước khi kéo, vừa làm xong, đã chứng minh một điều: có thể báo trước bằng lớp phủ và bằng `rail_dx` mà không dựng lại nguồn kéo (nsh 0.10.0 ngắt cú kéo khi nguồn bị gỡ). Change này giữ nguyên cách đó.

Người dùng đã chốt (ticket `.scratch/bottom-view-dnd-ux/issues/03-merge-model.md`):

- Mọi cột ngang nhau. Mặc định chỉ có một cột.
- Kéo là dời cả nhóm.
- Thanh tab của một cột: vào cột đó. Dải mép của bất kỳ cột nào: tạo cột mới cạnh cột đó. Giữa thân: không làm gì.
- Menu chỗ đặt: Split Left, Split Right, Move to ▸, Open in new window.

## Goals / Non-Goals

**Goals:**
- Thả vào đâu thì nằm ở đó. Kết quả luôn khớp với lớp phủ.
- Một mô hình duy nhất cho mọi cột: một kiểu dữ liệu, một hàm dựng cột, một bộ quy tắc thả.
- `decide` gọn lại còn ba loại kết quả, kèm nhãn hành động.
- `Layout` vẫn `Copy + PartialEq` để `DropPlan` so sánh được và `decide` vẫn là hàm thuần.
- File `bottom_view.tsv` cũ được đọc đúng, không mất chỗ đặt người dùng đã sắp.

**Non-Goals:**
- Không chia dọc (cột trên/dưới).
- Không kéo từng tab riêng lẻ ra khỏi nhóm.
- Không kéo bằng tab. Đó là ticket 01, làm riêng; mô hình này không cản.
- Không đổi Window (cửa sổ riêng) và chip đưa về.
- Không làm con trỏ Grab và gợi ý ở vùng chết (ticket 05 và 06).

## Decisions

### 1. Dữ liệu: cột của từng nhóm, cộng thông tin của từng cột

```rust
pub enum Slot { Col(u8), Window }          // u8 < 4

pub struct Layout {
    pub slot: [Slot; 4],        // theo idx(k)
    pub order: [FpTab; 4],      // thứ tự nhóm trong một cột (lọc theo cột)
    pub open: [FpTab; 4],       // nhóm đang mở của cột i
    pub widths: [f32; 4],       // độ rộng của cột i (cột cuối lấp phần còn lại)
    pub bottom_h: f32, pub left_w: f32, pub right_w: f32,
}
```

- Số cột tối đa là 4, vì chỉ có 4 nhóm. Chỉ số cột luôn liền nhau, từ 0 đến n−1: sau mỗi phép đổi, hàm `normalized()` dồn lại các cột rỗng.
- Các phép thuần trên `Layout`: `join(k, col, before: Option<FpTab>)`, `split(k, col, side)`, `to_window(k)`, `back(k)` (về cột 0, ở cuối), `columns() -> Vec<Vec<FpTab>>`.
- Một cột mà mọi nhóm đều không có mặt (Terminal trên file tĩnh) thì không vẽ, nhưng vẫn giữ trong `Layout`, như cách Terminal đang được xử lý.

*Phương án khác:* `Vec<Column>`. Không chọn, vì `Vec` không `Copy`. `DropPlan` và `decide` cần so sánh `Layout` rẻ, và memo `arrangement` cũng đang dựa trên `Copy`.

### 2. Một hàm dựng cột

`column(w, i)` dựng một island gồm hàng tab (các group box của cột, `place_btn` trên nhóm đang mở) và phần thân của nhóm đang mở. Hàm này thay cho bộ ba `tab_row` / `split_bar` / `side_part`. Mỗi cột trừ cột cuối có splitter ở mép phải. Khi chỉ có một cột thì không có island (vẽ phẳng như hiện nay). Từ hai cột trở lên thì mỗi cột là một island có khoảng `GAP` giữa các cột.

`dynamic()` bên ngoài chỉ đọc `arrangement`, tức `(slot, order)`, nên đổi độ rộng hay báo trước không dựng lại gì.

### 3. Quy tắc thả: ba loại kết quả

```
 pointer ở đâu                         →  DropPlan.kind          zone / báo trước
 ─────────────────────────────────────────────────────────────────────────────────────
 thanh tab của cột c, k đã ở c         →  Reorder                rail_dx (trượt), không lớp phủ
 thanh tab của cột c, k ở chỗ khác     →  Join { c, before }     cả cột c + vạch chèn trên thanh tab
 thân cột c, dải mép trái/phải         →  Split { c, side }      nửa cột c phía đó
 thân cột c, giữa                      →  None
 ngoài Bottom View                     →  None
```

- Dải mép dùng `edge_band(col.w)`, giống bản hiện tại.
- `decide` trả `None` khi layout không đổi. Ví dụ `[A] [B]`, A đứng một mình, kéo A vào mép trái của B: kết quả vẫn là `[A] [B]`, nên không hiện gì. Còn mép phải của B cho ra `[B] [A]`, tức đổi chỗ hai cột một cách tự nhiên.
- `DropPlan` thêm `kind: DropKind` để chọn nhãn ("Split left", "Split right", "Join tabs") và `insert_x: Option<f32>` để vẽ vạch chèn. Bỏ `flip_side_for_anchor`, `merge_to_tab`, `detach_to_side`, `beside`.

### 4. Nhóm đang mở và phần đang làm việc

- Mỗi cột có `open[i]`. Bấm một tab thì mở nhóm đó trong cột của nó.
- "Phần người dùng đang làm việc" (`focused`) là cột được bấm hoặc mở gần nhất. Chỉ tab đang mở của cột đó có tên đậm.
- `open_on(w, k)` (⌘I, ⌃`, ⇧⌘B, New Focus Tab) mở nhóm k trong cột của nó và focus cột đó. Nếu k đang ở Window thì giữ nguyên như hiện nay.
- Khi một nhóm rời cột, `open[i]` của cột đó chuyển sang nhóm có mặt đầu tiên còn lại (`fix_open` cho từng cột).

### 5. Menu và lệnh

- Menu chỗ đặt: "Split Left", "Split Right" (mờ đi khi nhóm đứng một mình trong cột, vì tách cũng không đổi gì), "Move to ▸" với mỗi cột khác một mục (tên các nhóm của cột, ví dụ "Focus · Bookmarks"), và "Open in new window".
- Chip của nhóm ở Window: hiện ở cuối thanh tab của cột 0. Bấm vào thì nhóm về cuối cột 0.
- Lệnh: `bottom_view.inspector_split` → "Inspector: Split Right" (giữ id để shortcut "Split Right" cũ vẫn chạy), `…_left` → Split Left, `…_tab` → "Move to the First Column", `…_window` giữ nguyên. Terminal tương tự.

### 6. `bottom_view.tsv`

Format mới:

```
col.focus      0
col.bookmarks  0
col.terminal   window
col.inspector  1
order          focus bookmarks terminal inspector
open.0         bookmarks
width.0        520
bottom_h …  left_w …  right_w …
```

Đọc file cũ (có `place.*`): các phần `left` theo `order`, mỗi phần một cột; tiếp theo là một cột chứa mọi phần `tab` (nếu có); sau đó các phần `right`, mỗi phần một cột; `window` giữ nguyên. `split_w.<k>` cũ thành độ rộng của cột chứa k. Đọc xong thì `normalized()`. Ghi luôn ra format mới.

### 7. Báo trước: giữ cơ chế của `bottom-view-drop-preview`

`drag_over`, `drag_left`, `drop_group`, `rail_dx`, `plan`, `dragged` và lớp phủ `drop_zone` giữ nguyên. Chỉ đổi:

- `DropGeom`: thay `center` và `parts` bằng `cols: [Option<Rect>; 4]` (khung của từng cột) và `bars: [Option<Rect>; 4]` (thanh tab của từng cột). `groups` vẫn là khung từng group box.
- Lớp phủ hiện nhãn theo `kind`, và một vạch dọc 2pt tại `insert_x` trên thanh tab khi là `Join`.
- `rail_dx` chỉ dùng cho `Reorder` (trong cùng cột).

## Risks / Trade-offs

- [Đổi format file cấu hình] → Có chuyển đổi từ format cũ, kèm unit test với các file cũ thật (`split`, `float`, `place.*`). Không ghi đè cho tới khi layout đổi lần đầu, giống cách hiện nay.
- [Người dùng quen Left/Right/Back to tab] → "Split Left / Split Right" vẫn nằm ở cùng chỗ trong menu, và lệnh giữ id cũ nên shortcut vẫn chạy.
- [Nhiều cột hẹp trên màn hình nhỏ] → Tối đa 4 cột. `min_width` của một cột là mức lớn nhất trong các nhóm của nó (Focus 360, Bookmarks 260, Inspector và Terminal 220). Splitter giữ giới hạn này như hiện nay.
- [Dựng lại nguồn kéo khi đổi cấu trúc] → Không đổi gì trong lúc kéo (giữ quyết định của `bottom-view-drop-preview`). Test giao diện kéo qua nhiều vùng rồi mới thả.
- [Chip Window ở cột 0 khó thấy khi cột 0 hẹp] → Chấp nhận. Lệnh trong Command Palette vẫn đưa nhóm về được.

## Migration Plan

1. Archive `bottom-view-drop-preview` trước (change này dựa trên mã của nó).
2. Đổi `Layout`, đọc và ghi file, kèm unit test chuyển đổi.
3. View theo cột, rồi `decide` mới, rồi menu và lệnh.
4. Muốn quay lại thì revert commit. File mới không đọc ngược được bằng bản cũ: bản cũ sẽ bỏ qua các dòng `col.*` và về layout mặc định. Như vậy không lỗi, chỉ mất cách sắp.

## Open Questions

- Tên lệnh "Move to the First Column" có rõ không, hay nên là "Move back with the others"?
- Có cần lệnh hoặc mục menu "Close column" (gộp mọi nhóm của cột vào cột bên trái) không?
- Khi kéo nhóm vào cột khác, các box của thanh tab đích có nên trượt nhường chỗ (như `Reorder`) thay vì chỉ có vạch chèn không? Bản đầu tiên dùng vạch chèn.

## Ghi chú khi làm

- `DropPlan` cuối cùng là `{ layout, kind, share, zone, line, slot }`. Nhóm được kéo luôn thành nhóm đang mở của cột nó vào và được focus (`apply`), nên không cần `open` / `focus` trong plan. `insert_x` thành `line: Option<Rect>` (khung của vạch chèn).
- `decide` so bố cục theo các nhóm đang hiện. Như vậy một cú thả chỉ dời nhóm vắng mặt (Terminal trên file tĩnh) được coi là không đổi gì: không lớp phủ, thả xuống không làm gì.
- Các phép dời gom vào `move_to(w, k, MoveTo::{Split(right), Join(c), First, Window})`, thay vì tách thành `split_to` / `join_to` / `to_window` / `back` riêng.
- Id trong UI: mỗi cột là `bv-col-{c}`, hàng tab của nó là `bv-tabs-{c}`, splitter là `col-splitter-{c}`, lớp phủ là `bv-drop-zone` / `bv-drop-label` / `bv-drop-line`. Tab của Inspector và Terminal ở mọi cột đều là `bv-tab-insp` / `bv-tab-term`.
