# 03: Thả vào island nào thì nằm ở island đó

**Status:** resolved

Parent: `.scratch/bottom-view-dnd-ux/PRD.md`

**Blocked by:** None. Đây là quyết định mô hình, nên hỏi bằng grilling trước khi làm.

**Vấn đề:** mô hình hiện tại chỉ có một nơi chứa được nhiều nhóm, là hàng tab. Mỗi island bên chỉ chứa đúng một nhóm. Vì vậy "thả nhóm A lên thanh tab của island B" được xử lý bằng `merge_to_tab(B)`: B về hàng tab, chứ A không vào island của B.

Ví dụ với 3 nhóm, Focus ở Left và `[Bookmarks, Inspector]` ở hàng tab. Kéo Bookmarks lên thanh của Focus:
- Người dùng nghĩ kết quả sẽ là `[Focus, Bookmarks] | [Inspector]`.
- Thực tế ra `[Focus, Bookmarks, Inspector]`, một hàng duy nhất.

**Các hướng:**
1. Island chứa được nhiều nhóm, tức mỗi island là một hàng tab riêng giống khung của editor. Đổi `Layout`: thay vì `places[k]` thì thành danh sách các cột, mỗi cột là danh sách nhóm. Đây là thay đổi lớn: ảnh hưởng `bottom_view.tsv`, lệnh Move, menu chỗ đặt, ADR.
2. Giữ mô hình, nhưng không cho thả lên thanh island nữa (bỏ nhánh `MergeSideIntoTab`). Muốn gộp thì kéo island về hàng tab. Ít đổi, nhưng mất một thao tác.
3. Giữ mô hình, chỉ làm rõ bằng lớp phủ (ticket 02). Rẻ nhất, nhưng kết quả vẫn trái với kỳ vọng.

**Cần quyết:** hướng nào. Nếu chọn 1 thì cần một OpenSpec change và ADR riêng.

## Comments

**2026-12-17, người dùng:** chọn hướng 1, island chứa được nhiều nhóm. Mỗi island là một hàng tab riêng; thả nhóm vào thanh tab của island nào thì nhóm nằm ở island đó. Bước tiếp: làm rõ mô hình (các câu hỏi bên dưới), rồi viết OpenSpec change và ADR.

**2026-12-17, người dùng chốt thêm:**
- Mọi cột ngang nhau. Bottom View là một dãy cột, cột nào cũng là một hàng tab. Mặc định chỉ có một cột chứa mọi nhóm. Không còn cột giữa đặc biệt; Left/Right không còn là chỗ đặt riêng.
- Đơn vị kéo vẫn là cả nhóm (mọi Focus Tab đi cùng nhau, mọi danh sách Bookmarks đi cùng nhau).
- Vùng thả: trên thanh tab của một cột thì vào cột đó (có vạch chèn); ở dải mép trái/phải của bất kỳ cột nào thì tạo cột mới ngay cạnh cột đó; giữa thân thì không làm gì.
- Menu chỗ đặt: Split Left, Split Right (cột mới cạnh cột hiện tại), Move to ▸ (các cột khác), Open in new window.

**2026-12-17:** OpenSpec change `openspec/changes/bottom-view-columns/` (gồm cả ticket 02) và `docs/adr/0034-the-bottom-view-is-a-row-of-equal-columns-and-a-group-dropped-on-one-joins-it.md`. Chưa làm code.

**2026-12-17:** làm xong trong worktree `.claude/worktrees/bottom-view-columns` (nhánh `claude/bottom-view-columns`). Test `bottom_view` và unit test `bottom::` qua. Còn đo độ mượt trên WARP (task 7.5).
