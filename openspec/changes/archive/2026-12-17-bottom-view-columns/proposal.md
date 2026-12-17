## Why

Người dùng đã thử tay bản báo trước khi kéo thả (change `bottom-view-drop-preview`) và thấy kết quả khó đoán. Thả Bookmarks lên thanh tab của island Focus thì cả Bottom View gộp lại thành một hàng tab. Lý do nằm ở mô hình: chỉ hàng tab ở giữa chứa được nhiều nhóm, mỗi island bên chỉ chứa đúng một nhóm. Vì vậy hệ thống không thể đặt nhóm vào island người dùng nhắm, và phải kéo island đó về hàng tab. Ngày 2026-12-17 người dùng chọn đổi mô hình: thả vào đâu thì nằm ở đó (`.scratch/bottom-view-dnd-ux/issues/03-merge-model.md`).

## What Changes

- **BREAKING:** Bottom View là một dãy **cột** ngang nhau, xếp từ trái sang phải. Cột nào cũng là một hàng tab riêng, chứa một hoặc nhiều nhóm (Focus Tabs, Bookmarks, Terminal, Inspector), hiện nhóm đang mở của nó bên dưới. Mặc định chỉ có một cột chứa mọi nhóm.
- **BREAKING:** bỏ ba chỗ đặt Tab / Left / Right. Một nhóm giờ ở **một cột**, hoặc ở **cửa sổ riêng** (Window, giữ nguyên). Không còn cột giữa đặc biệt, không còn quy tắc "neo cột Tab".
- Kéo vẫn dời cả nhóm. Các vùng thả:
  - Trên thanh tab của một cột: nhóm vào cột đó, ở vị trí có vạch chèn. Nếu nhóm đang ở chính cột đó thì đây là đổi thứ tự, các khung trượt như hiện nay.
  - Ở dải mép trái hoặc phải của bất kỳ cột nào: tạo một cột mới ngay cạnh cột đó.
  - Giữa thân cột: không làm gì.
  - Cột không còn nhóm nào thì biến mất.
- Lớp phủ nói rõ hành động: "Split left", "Split right", "Join tabs". Vùng tô là nơi nhóm sẽ chiếm sau khi thả. Gồm luôn ticket 02.
- **BREAKING:** menu chỗ đặt (icon chỗ đặt, chuột phải trên tab) đổi thành: Split Left, Split Right (cột mới cạnh cột hiện tại), Move to ▸ (từng cột khác, gọi theo tên các nhóm trong cột), Open in new window. Bỏ "Left", "Right", "Back to tab".
- **BREAKING:** các lệnh Command Palette dời Inspector và Terminal đổi thành Split Left, Split Right, Move to the First Column, Move to a New Window. Giữ id cũ để shortcut người dùng đã gán vẫn chạy.
- Mỗi cột nhớ nhóm đang mở và độ rộng của nó. Cột cuối lấp phần còn lại. Tách cột mới thì các cột chia đều độ rộng, như hiện nay.
- `bottom_view.tsv` sang format mới. File cũ được đọc và chuyển đổi: các phần Left, mỗi phần thành một cột riêng, đứng trước cột hàng tab; các phần Right đứng sau.
- ADR mới (ADR-0034) và đoạn định nghĩa Bottom View trong `CONTEXT.md` được viết lại cho mô hình cột.

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `bottom-view-layout`: thay requirement "Ba chỗ đặt của một phần" bằng "Cột của Bottom View"; sửa "Icon và menu chỗ đặt", "Kéo thả một phần" và "Lệnh dời Inspector và Terminal" theo mô hình cột.

## Impact

- `crates/log_nsh/src/bottom/layout.rs`: `Layout` đổi từ `places[4]` sang cột của từng nhóm, cộng nhóm đang mở và độ rộng của từng cột. Đọc và ghi `bottom_view.tsv`, có chuyển đổi từ format cũ.
- `crates/log_nsh/src/bottom/view.rs`: mỗi cột dựng một hàng tab, tức là `tab_row` dùng cho cả cột thay vì `tab_row` + `split_bar` + `side_part`.
- `crates/log_nsh/src/bottom/dnd.rs`: `decide` viết lại với ba loại kết quả (vào cột, tách cột, đổi thứ tự trong cột), lớp phủ có nhãn hành động.
- `crates/log_nsh/src/bottom/mod.rs`: `place` / `move_to` / `place_items` / `active` / `open_on` / các lệnh. Những chỗ gọi từ ngoài: `palette_ui.rs`, `inspector.rs`, `history.rs`, `focus_pane.rs`.
- `crates/log_nsh/tests/bottom_view.rs`: viết lại phần chỗ đặt và kéo thả.
- `openspec/specs/bottom-view-layout/spec.md`, `CONTEXT.md` (Bottom View, Terminal, Inspector), `docs/adr/0034-…`.
- Phụ thuộc: change `bottom-view-drop-preview` phải được archive trước. Change này sửa cùng requirement "Kéo thả một phần" và dùng lại cách báo trước mà không dựng lại nguồn kéo.
