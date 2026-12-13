## Context

Phím một chữ đã có tiền lệ: `m` (Marker), `h` (Highlight everywhere), `b` (Bookmark) đăng ký trong `more_cmds.rs` và chỉ chạy khi bàn phím ở view log. Next/Prev Error dùng ⌘E / ⌘⇧E. Nhảy tới Warning hiện chỉ có qua số warning trên status bar (`jump_marked(WARN_MARK, true)`), không có Command.

## Goals / Non-Goals

**Goals:** mỗi lần nhảy thường dùng có một phím mặc định, dễ nhớ, không chặn việc gõ chữ.

**Non-Goals:** đổi phím của Error hay Marker; thêm phím cho Match (đã có ⌘G/⏎).

## Decisions

1. **Phím một chữ, Shift cho chiều ngược lại**, như lnav: `u`/`⇧U` Bookmark, `w`/`⇧W` Warning. Thay cho: ⌘-tổ hợp — phần lớn ⌘-tổ hợp gần tay đã dùng, và người dùng lnav đã quen cặp này.
2. **Break dùng `r`/`⇧R`** ("rotated/reconnected"). lnav không có Break; `r` đang trống. Đây là lựa chọn của change này, chưa có tiền lệ — người dùng có thể đổi ở bước review.
3. **Không thêm phím một chữ cho Error** để không có hai phím mặc định cho cùng một việc; ⌘E giữ nguyên.
4. **Keymap của người dùng thắng**: khi người dùng đã gán một phím trong số này cho Command khác, phím mặc định mới không được gán cho Command của change này (trang Keymap hiện Command đó không có phím).

## Risks / Trade-offs

- [Gõ nhầm một chữ khi tưởng con trỏ đang ở ô Search] → chỉ đổi dòng hiện tại, không sửa gì; giống `m`/`h`/`b` hiện có.
- [`r` khó nhớ là Break] → tên Command và tooltip ghi rõ phím; đổi được ở Keymap.

## Open Questions

- Có muốn `e`/`⇧E` làm phím phụ cho Error để đồng bộ với `w`/`⇧W` không?
