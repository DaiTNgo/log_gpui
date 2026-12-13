## Context

Hàng tab của Bottom View nằm trong `crates/log_nsh/src/bottom/view.rs`. `tab_of` tô nền `BG` cho mọi tab của nhóm đang lit (cả nhóm trắng), thêm một gạch accent tuyệt đối (`bottom: -4px`, test id `…-lit`) dưới tab đang mở; `actions` vẽ một dải `flex_1` nền `BG` bo góc sau tab cuối của nhóm đang mở, chứa +, chỗ đặt, Copy, ⋯, và với Inspector cả `where_text`, `path_text`, Pretty. `group_tabs` và `split_bar` vẽ tab cho phần ở Left/Right và trong cửa sổ riêng, dùng chung `tab_of`. `bottom_view` đặt hàng tab và nội dung, cùng phần Left/Right, sát vào Main View với một viền trên.

Status bar đã đổi trước change này: `kit::bar_btn` (icon accent khi bật, không nền) thay `icon_btn` ở `status_bar.rs`, `devices/tab.rs`, `devices/files.rs`; footer của `right_dock.rs` và `devices/files.rs` bỏ nền `ACCENT_SOFT`.

Ràng buộc: app phải chạy ổn trên Cloud PC không GPU (WARP), và đọc được trên mọi theme Zed (`pal::X.get()`, `readable()`).

## Goals / Non-Goals

**Goals:**
- Bottom View là island; mỗi nhóm một khung; tab dính; hành động trong khung; × khi rê chuột.
- Một nơi duy nhất vẽ tab (`tab_of`) cho hàng tab, cạnh Left/Right và cửa sổ riêng, để ba chỗ giống nhau.
- Giữ được kiểm thử "phần nào đang lit" trong `tests/bottom_view.rs`.

**Non-Goals:**
- Không biến Main View, dock hay status bar thành island.
- Không đổi hành vi chỗ đặt, kéo thả, phím tắt, hay nội dung các menu.
- Không làm dark mode riêng ngoài những gì theme Zed đã cho.

## Decisions

1. **Nền quanh island lấy một token mới `pal::WELL`.** Light: tối hơn `DOCK` một bậc; theme Zed: map từ `background` (khối dùng `panel.background` / `editor.background` như hiện nay). Thay thế đã xét: dùng `CHROME` — bỏ vì trên vài theme `CHROME` trùng `DOCK`, khe biến mất.

2. **Khung nhóm là một `view` có viền 1 px `pal::LINE`, góc vuông, không viền đáy; tab ngăn nhau bằng vạch 1 px `LINE` cao hết khung, tab không mở sẫm nhẹ khi rê chuột (`pal::hovered(DOCK)`), cũng góc vuông**, ngồi trên đáy hàng tab; hàng tab có `items_end`, `gap(8)`, đệm trên 6 px. Tab đang mở dịch xuống 1 px và mang nền `BG` để che viền đáy của hàng tab — cách "tab dính" thông dụng, không cần vẽ viền từng cạnh. Thay thế: vẽ viền từng tab và bỏ viền hàng — nhiều node hơn, góc nối dễ lệch.

3. **Trạng thái lit chỉ đổi màu chữ** (`FG` khi lit, `MUTED` khi không), nền dính giữ nguyên. Test id `…-lit` chuyển sang gắn vào phần tử chữ khi lit, nên `tests/bottom_view.rs` không phải đổi ý nghĩa.

4. **`actions(w, k)` thành con cuối của khung nhóm đang mở, sau một vạch dọc cao hết khung; không còn `flex_1`.** Khung khác không có hành động, kể cả khi rê chuột: hiện chúng khi rê chuột làm xô hàng tab (người dùng đã thấy và bỏ). Dải `bv-actions` bị bỏ; test id chuyển thành `bv-actions-<group>`.

5. **Inspector: `path_text` rời hàng tab, thành `label` (tooltip) của `where_text`**; `where_text` được `truncate` và `min_w(0)` để bị cắt trước Pretty và icon chỗ đặt.

6. **× chỉ khi rê chuột, chỗ luôn giữ** cho mọi tab qua `tab_of`: một ô trống 16 px luôn có sẵn, nút × chỉ được vẽ vào ô đó khi chuột ở trên tab; nhờ vậy tab không rộng ra khi rê chuột.

7. **Island chỉ khi có phần ở bên**: một `computed` (có phần ở Left/Right) đổi nền ngoài (`WELL` / `BG`) và đệm (6 px / 0) của `bottom_view`; `island(split)` chỉ có viền `LINE`, bo 8 px khi tách. Phần Left/Right luôn là island, khe 6 px, tay kéo resize trong khe. Viền trên của Bottom View giữ nguyên.

## Risks / Trade-offs

- [Muốn tạo Focus Tab hay danh sách mới khi nhóm khác đang mở thì phải mở nhóm đó trước] → ⌘⇧F vẫn tạo Focus Tab từ bất cứ đâu; menu chuột phải của tab vẫn còn.
- [Mất ~12 px chiều cao và ~12 px chiều ngang cho khe] → khe 6 px, không 8 px; Bottom View vẫn kéo cao được.
- [Theme Zed có `background` trùng `panel.background`] → `WELL` qua `readable`-kiểu bước sáng/tối nhẹ khi hai màu quá gần.
- [Khung Inspector dài khi mở] → `where_text` cắt ngắn trước; đường dẫn chỉ còn trong tooltip.

## Open Questions

- Khe 6 px hay 4 px quanh island — chốt khi xem trên app thật, trên Cloud PC.
