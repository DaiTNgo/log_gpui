## Context

Một hàng của Parsed View được dựng trong `grid::parsed_row` (`crates/log_nsh/src/grid.rs`), một hàng của Focus Tab được dựng trong `focus_pane.rs`. Cả hai dùng chung `gutter`, `cell` và `text_cell`. Hiện tại một hàng gồm:

| Phần | View |
|---|---|
| Ô của `virtual_list`, `dynamic`, view của hàng (nền, hover) | 3 |
| Gutter: khung (viền phải, nền khi được chọn), ô Marker (rỗng trên hầu hết hàng), số dòng | 3 |
| Mỗi cột: `cell` (chiều rộng, padding, `overflow_hidden`, vùng `selectable`) và view chữ (một `Text` với các span của Syntax Color, Search, Marker) | 2 × số cột |
| Viền phải của TIMESTAMP nằm trên `cell` của TIMESTAMP | — |

Với 5 cột, một hàng có khoảng 15 view, trong đó khoảng 9 view tự vẽ (nền, viền hoặc chữ) nên có layer riêng. `virtual_list` dựng thêm một màn hình hàng ở mỗi phía (`OVERSCAN = 1.0` trong nsh-core), nên một cửa sổ 1440×900 có khoảng 56–84 hàng được dựng cùng lúc. Design trực quan: https://claude.ai/artifact/Kvt2mLX3e9wLV8hCgMTriv (số view và layer trong đó là ước lượng).

Ràng buộc đã chốt (CONTEXT.md): Columns Line Up; không có Sticky Column; MESSAGE không bao giờ bị cắt; chọn chữ chỉ trong một ô (`parsed-view-fidelity`, "Chọn text trong một ô"). Hai change sau (Gutter cố định, Column Resize Handle) sẽ dựa vào việc mỗi ô có chiều rộng riêng tính bằng pixel.

## Goals / Non-Goals

**Goals:**
- Mỗi ô là một view; bỏ view ô Marker rỗng; đường kẻ dọc của Gutter và TIMESTAMP vẽ một lần cho view. Mục tiêu khoảng 9 view mỗi hàng (ước lượng).
- Hình thức và hành vi không đổi ở Parsed View và Focus Tab.
- Đo footprint lúc start và `frame_probe`, trước và sau.

**Non-Goals:**
- Gutter cố định, bóng mờ khi cuộn ngang: change sau.
- Column Resize Handle, cắt chữ bằng "…": change sau. Change này giữ cách cắt hiện tại (cắt thẳng ở mép ô).
- Đổi overscan của nsh, đổi Row Cache hay log_core.
- Gộp cả hàng thành một view chữ (Cách 3 trong design): bị loại vì vi phạm Columns Line Up.
- Bottom View ngoài Focus Tab, các dock, Inspector.

## Decisions

### 1. Ô là view chữ, không có view bọc

`cell(w)` hiện trả về một `View` bọc quanh chữ. Thay vào đó, các style của ô (`w`, `h_full`, `flex_none`, `px`, `overflow_hidden`, căn giữa theo chiều dọc) đặt thẳng lên `Text` mà `painted_marked` / `painted_message` trả về. `Styled` của nsh áp dụng cho mọi `Element`, kể cả `Text`. MESSAGE dùng `flex_1` như hiện tại.

Căn giữa theo chiều dọc: `cell` hiện dùng `justify_center` trên view bọc. Với ô là `Text`, hàng đã có `items_center`, nên `Text` không cần `h_full`. Nếu bỏ `h_full` thì vùng bấm của ô thấp hơn hàng, nhưng bấm vào hàng vẫn chọn hàng nhờ `on_press` ở ô của list. Cần kiểm tra lại khi làm: chọn chữ phải bắt đầu được ở mọi điểm của ô, không chỉ trên dòng chữ.

*Phương án khác:* giữ view bọc và bỏ view chữ (đặt chữ thẳng vào view bọc). nsh không cho một `View` tự mang chữ có span, nên không làm được.

### 2. Vùng chọn chữ của ô

Hiện `text_cell` đặt `selectable(true)`, `selection_menu` và `on_text_selection_change` lên view bọc. Theo tài liệu nsh, `selectable` biến một view thành một vùng mà các chữ bên trong chọn cùng nhau, và chỉ vùng `selectable` ngoài cùng báo sự kiện. Mỗi ô là một vùng riêng, nên vùng chọn không đi ra ngoài ô.

Quyết định: đặt ba thuộc tính đó thẳng lên `Text` của ô. `selectable` thuộc trait `Element`, nên `Text` nhận được. Việc đầu tiên khi làm (task 1.1) là kiểm tra trên nền tảng macOS rằng một `Text` có `selectable(true)`: (a) chọn được chữ, (b) không cho vùng chọn tràn sang ô bên cạnh, (c) báo `on_text_selection_change` và mở `selection_menu`.

*Nếu không đạt:* giữ view bọc cho ô (bỏ quyết định 1). Change vẫn còn quyết định 3 và 4, và số view mỗi hàng giảm từ khoảng 15 xuống khoảng 14, kém xa mục tiêu. Khi đó dừng lại và báo số đo, không tự chọn hướng khác.

### 3. Ô Marker chỉ có khi hàng có Marker

`gutter` hiện luôn thêm một view rộng `sp::MD` cho tam giác Marker. Quyết định: khi `marker` là `None`, không thêm view đó; số dòng giữ đúng vị trí bằng cách cộng `sp::MD + sp::XS` (độ rộng ô Marker cộng khoảng `gap`) vào padding trái của số dòng. Khi có Marker thì giữ nguyên như hiện tại.

### 4. Đường kẻ cột vẽ một lần cho view

Hai đường kẻ dọc hiện vẽ ở từng hàng (chỉ đường TIMESTAMP được chuyển thành vẽ một lần, xem dưới): `border_r` của khung Gutter (`sp::HAIR`, `pal::LINE_FAINT`; hàng đang chọn thì `sp::XXS`, `pal::ACCENT`) và `border_r(1.0)` của ô TIMESTAMP (`pal::LINE`).

Quyết định:
- Đường kẻ TIMESTAMP: một lớp phủ `absolute`, không nhận chuột, cao bằng vùng hàng, nằm trong nội dung cuộn ngang (`hscroll`) của Main View và của Focus Tab, chứa một view mảnh ở mép phải của TIMESTAMP (màu `LINE`, vị trí đọc từ `w.widths` và vị trí cột trong `view_cols`, nên khi chiều rộng đổi thì đường kẻ đi theo). Lớp phủ cuộn ngang cùng các hàng.
- Đường kẻ Gutter **không** vào lớp phủ: nó vẫn là `border_r` của view Gutter của từng hàng (`HAIR`, `LINE_FAINT`; hàng đang chọn `XXS`, `ACCENT`). Viền là style của view có sẵn, không thêm view. Lý do: lớp phủ phải nằm trên các hàng (nền hàng đục), nên một đường `HAIR` của lớp phủ sẽ đè lên pixel phải của viền nhấn 2 pt, làm hàng đang chọn nhìn khác đi (đã gặp khi làm). Gutter cố định ở change sau sẽ lo lại chỗ này.
- TIMESTAMP không có viền ở từng hàng.
- Đường kẻ chỉ có khi cột TIMESTAMP đang hiện. TIMESTAMP luôn hiện theo ADR-0021, nên trên thực tế đường kẻ luôn có.
- Hàng có nền riêng (hàng đang chọn, Highlight Rule, hover) không được che đường kẻ: lớp phủ phải nằm trên các hàng theo thứ tự vẽ.

*Phương án khác:* vẽ đường kẻ bằng nền của khoảng trống giữa các cột. Cách này đổi cách tính chiều rộng cột và đụng vào change Column Resize Handle sau này, nên không chọn.

Change Gutter cố định sau này sẽ chuyển Gutter (cả đường kẻ của nó) sang lớp cố định. Đường kẻ TIMESTAMP vẫn ở lớp cuộn.

### 5. Đo

- Footprint: chạy cùng bản build (debug) trước và sau, cùng `spaces.json` của người dùng, đo `footprint` và `vmmap --summary` sau khoảng 20 giây, như cách đã đo ra con số 142 MB. Đo cả với config trống.
- Thời gian khung hình: `cargo bench --bench frame_probe` trước và sau.
- Hình thức: chụp Main View và Focus Tab trên cùng Log Space, có đủ các trường hợp (dòng hiện tại, Marker, Bookmark, Time Gap, Break, Highlight Rule, Search Match, Continuation Line, chữ Hán và emoji trong MODULE), rồi so ảnh.

## Risks / Trade-offs

- [`Text` có `selectable` không hành xử như vùng chọn riêng] → Task 1.1 kiểm tra trước mọi việc khác; nếu không đạt thì dừng và báo (quyết định 2).
- [Bỏ `h_full` làm vùng bấm hoặc vùng kéo chọn của ô thấp hơn hàng] → Đặt `h_full` lên `Text` nếu nsh vẫn căn chữ giữa theo chiều dọc; nếu không thì dùng `py` để `Text` cao bằng hàng. Kiểm tra bằng tay.
- [Lớp phủ đường kẻ lệch 1 px so với vị trí viền cũ, nhất là trên màn hình không phải Retina] → Làm tròn vị trí về pixel của màn hình; so ảnh chụp ở cả 1× và 2×.
- [Hàng có Break phía trên cao gấp đôi; đường kẻ chung chạy qua cả phần Break] → Hiện viền ở từng hàng cũng chạy qua hàng cao, nhưng phần Break là view riêng không có viền. So ảnh hàng có Break; nếu khác thì Break vẽ nền che đường kẻ.
- [Test tìm ô theo `row_id` của view bọc] → `row_id` chuyển sang `Text` của ô, giữ nguyên tên.
- [Số liệu tiết kiệm thấp hơn ước lượng vì lưới chỉ là một phần của khoảng 3.160 view] → Không đặt ngưỡng; báo số đo thật.

## Migration Plan

Không có dữ liệu hay định dạng nào đổi. Quay lại bằng cách revert commit.

## Open Questions

- Không có. Kết quả task 1.1 quyết định change đi tiếp hay dừng.
