# 06: Phản hồi ở vùng chết

**Status:** resolved

Parent: `.scratch/bottom-view-dnd-ux/PRD.md`

**Blocked by:** None

**Vấn đề:** giữa thân cột hàng tab không hiện gì. Người dùng không biết là chưa kéo tới vùng thả hay là kéo bị lỗi.

**Đề xuất (chọn một):**
- Trong suốt cú kéo, hiện mờ hai dải mép (viền đứt, không có nhãn), để người dùng thấy chỗ nào thả được. Dải nào đang ở dưới con trỏ thì sáng lên thành lớp phủ như bây giờ.
- Hoặc ở vùng chết, hiện một nhãn nhỏ cạnh con trỏ: "Drop near an edge to split".

- [ ] Chọn cách cùng người dùng
- [ ] Test: ở vùng chết có gợi ý, thả xuống vẫn không đổi gì

## Comments

**2026-12-17, người dùng:** đồng ý kéo bằng tab, long press hiện proxy ngay. Làm trong change `bottom-view-drag-by-tab`.

**2026-12-17:** đã làm trong change `bottom-view-drag-by-tab` (chưa thử tay).
