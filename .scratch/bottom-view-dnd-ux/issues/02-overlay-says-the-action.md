# 02: Lớp phủ nói rõ hành động và trùm đúng kết quả

**Status:** resolved

Parent: `.scratch/bottom-view-dnd-ux/PRD.md`

**Blocked by:** None (nếu 03 đổi mô hình gộp thì vùng tô của nhánh gộp làm theo 03)

**Vấn đề:** mọi nhánh của `DropPlan` đều hiện cùng một câu "Move here". Khi thả Bookmarks lên thanh tab của island Focus, lớp phủ trùm island Focus, nhưng kết quả là cả Bottom View gộp thành một hàng tab (video, khung 42→46).

**Đề xuất:**
- Nhãn theo hành động: "Split left", "Split right", "Back to tabs", "Swap", "Join tabs", có tên nhóm nếu cần ("Bookmarks → Left").
- Vùng tô bằng vùng nhóm (hoặc các nhóm) sẽ chiếm sau khi thả. Khi gộp về hàng tab, tô cột hàng tab sau khi gộp (trường hợp không còn cột bên nào thì là cả Bottom View), kèm một vạch chèn trên hàng tab ở vị trí nhóm sẽ vào.
- Thêm `kind` vào `DropPlan` (hoặc suy ra từ layout trước và sau) để chọn nhãn.

- [ ] Nhãn theo nhánh, viết tiếng Anh như phần UI còn lại
- [ ] Vùng tô cho các nhánh gộp, có vạch chèn trên hàng tab
- [ ] Unit test `decide` kiểm tra `kind` và `zone` của từng nhánh

## Comments

**2026-12-17:** gộp vào change `bottom-view-columns` (nhãn theo `DropKind`, vạch chèn khi Join).

**2026-12-17:** làm xong cùng change `bottom-view-columns`: nhãn "Join tabs" / "Split left" / "Split right", vạch chèn `bv-drop-line` khi Join.
