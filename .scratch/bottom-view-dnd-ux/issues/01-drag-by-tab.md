# 01: Kéo nhóm bằng chính tab của nó

**Status:** resolved

Parent: `.scratch/bottom-view-dnd-ux/PRD.md`

**Blocked by:** None

**Vấn đề:** chỉ icon chỗ đặt (`{id}-place`) mới kéo được. Icon nhỏ, trông như nút maximize, và chỉ hiện ở nhóm đang mở, nên muốn kéo Bookmarks thì phải bấm tab Bookmarks trước rồi mới tìm icon. Video tham chiếu kéo thẳng trên tab.

**Đề xuất:** cho phép kéo trên tab của nhóm, hoặc trên vùng trống của group box, ở cả hàng tab lẫn thanh của island. Bấm nhanh vẫn chuyển tab, nhấp đúp vẫn đổi tên danh sách Bookmarks, chuột phải vẫn mở menu. Nsh đã tự phân biệt bấm với kéo (kéo sau khi dịch 4pt). Icon chỗ đặt vẫn giữ menu.

**Cần quyết:** điều này đảo lại scenario "Chỉ icon chỗ đặt mới kích hoạt kéo nhóm" (commit `ff5e5987`). Lý do lúc đó là gì: tránh kéo nhầm khi bấm tab, hay vì giới hạn của bản tự viết?

**Rủi ro:** tab nằm trong `dynamic()` của hàng tab, nên nguồn kéo chỉ sống được khi hàng tab không bị dựng lại trong lúc kéo. Cách làm hiện tại (dịch bằng `rail_dx`, không đổi `order`) đã thoả điều này. Nút × trên tab phải chặn kéo.

- [ ] Quyết định với người dùng, sửa spec `bottom-view-layout`
- [ ] `drag_value` + `drag_preview` trên tab (Focus Tab, danh sách Bookmarks, Terminal, Inspector) ở hàng tab và trên thanh island
- [ ] Test: bấm nhanh chuyển tab, kéo tab thì vào chế độ kéo, × không kéo

## Comments

**2026-12-17, người dùng:** đồng ý kéo bằng tab, long press hiện proxy ngay. Làm trong change `bottom-view-drag-by-tab`.

**2026-12-17:** đã làm trong change `bottom-view-drag-by-tab` (chưa thử tay).
