# 04: Hàng tab: khung đang kéo đi theo con trỏ, các khung khác trượt có chuyển động

**Status:** needs-triage

Parent: `.scratch/bottom-view-dnd-ux/PRD.md`

**Blocked by:** task 1.2 của `bottom-view-drop-preview` (đo trên WARP)

**Vấn đề:** `rail_dx` đổi theo từng bước. Khung đang kéo nhảy vào chỗ đích, các khung khác nhảy sang, không có chuyển động (video, khung 6→12→18). Ở video tham chiếu, tab đang kéo dính theo con trỏ và các tab khác trượt mượt.

**Đề xuất:**
- Khung đang kéo: `dx = pointer_x − grab_x` (giới hạn trong hàng tab), cập nhật ở mỗi `on_drag_over`. Khi đang ở trên hàng tab thì ẩn `drag_preview`, để không có hai bóng. Preview có thể đổi theo một signal, nên không cần dựng lại nguồn kéo.
- Các khung khác: chuyển động khi đổi `left`, khoảng 120ms, dùng `animate_layout` hoặc `LayoutTransition` của nsh.
- Cập nhật `rail_dx` ở mỗi move nghĩa là ghi signal mỗi frame. Phải đo trên WARP: nếu giật thì giữ cách nhảy hiện tại và chỉ thêm chuyển động.

- [ ] Spike chuyển động bằng `animate_layout` trên group box
- [ ] Khung đang kéo đi theo con trỏ, preview ẩn khi ở trên hàng tab
- [ ] Đo trên Cloud PC
