# 05: Con trỏ báo đang cầm

**Status:** needs-triage

Parent: `.scratch/bottom-view-dnd-ux/PRD.md`

**Blocked by:** None

**Vấn đề:** trong lúc kéo, con trỏ lấy theo thứ nằm dưới nó: I-beam trên lưới (video, khung 26), bàn tay chỉ trên nút. Rê lên tay nắm cũng chỉ hiện bàn tay chỉ như mọi nút khác.

**Đề xuất:** dùng `Cursor::Grab` khi rê lên tay nắm kéo (icon chỗ đặt, và tab nếu làm 01). Trong lúc kéo (`b.dragged` là `Some`), phủ cả Bottom View bằng `Cursor::Grabbing`, giống `grab_cursor` của splitter, nhưng không được chặn hit-test của nsh drag. Nếu `pointer_events(None)` làm mất luôn cursor thì cần cách khác, ví dụ đặt cursor lên chính Bottom View theo signal.

- [ ] Grab khi rê, Grabbing khi kéo, kiểm tra trên macOS và Windows
