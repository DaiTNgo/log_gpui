## Context

Khung nhóm Bookmarks ở [bottom/view.rs](crates/log_nsh/src/bottom/view.rs) có nút Copy (`bm-copy`) và nút ⋯ (`bm-more`) mở menu "Copy as Markdown" / "Export…". Hai nút luôn có mặt (mờ khi rỗng) để khung không đổi chỗ khi danh sách đầy lên hay rỗng đi (`bottom_no_shift.rs`).

## Goals / Non-Goals

**Goals:** một lối ra duy nhất (Export); giữ khung không đổi chỗ.
**Non-Goals:** đổi nội dung Export; thêm "copy có ghi chú" bằng phím tắt (làm sau nếu cần); đổi nút Copy của Focus Tab.

## Decisions

**1. Một nút Export, id `bm-export`, thay cả hai nút.** Giữ chỗ của hai nút bằng một nút nên khung hẹp hơn, không đổi chỗ khi rỗng. Icon là hình khay có mũi tên lên, khai báo ngay trong `bottom/view.rs` như `MORE_ICON` (không đụng `kit.rs`). Tooltip "Export…" gợi rằng bấm sẽ hỏi nơi lưu. Lựa chọn khác: giữ ⋯ với một mục (bỏ: thêm một cú bấm vô ích).

**2. Xoá hẳn các hàm copy, không để lại.** `copy_bookmarked`, `copy_markdown`, `bookmarks_markdown`, `bookmarks_menu` chỉ được gọi từ hai nút này. `bookmarks_markdown_in` ở lại cho Export.

## Risks / Trade-offs

- [Mất cách dán nhanh Markdown có ghi chú vào chat mà không tạo file] → chấp nhận theo quyết định của người dùng; nếu cần sau này, thêm một phím tắt riêng.
