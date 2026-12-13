## Why

Khi một lần chạy lỗi, câu đầu tiên người debug hỏi là "lần này khác lần chạy tốt ở đâu". Hiện log_nsh không có cách đặt hai lần chạy cạnh nhau: người dùng mở hai tab rồi đọc qua lại, tự dò chỗ khác. Nghiên cứu ghi nhận so sánh lần chạy tốt với lần chạy lỗi là việc người dùng tự nêu là khó (Barik); Android Studio Logcat có Split để so hai bộ log. Ngày 2026-12-13 người dùng chốt Compare dạng git diff, gọn, và cách chọn lần chạy bằng một từ khoá bắt đầu do người dùng nhập.

## What Changes

- **Compare** (khái niệm mới): một loại tab riêng đặt hai **lần chạy** cạnh nhau như git diff.
- **Lần chạy** (khái niệm mới): đoạn log bắt đầu từ một dòng chứa **từ khoá bắt đầu** và kết thúc ngay trước lần từ khoá xuất hiện kế tiếp (hoặc ở cuối log). Từ khoá lặp bao nhiêu lần thì có bấy nhiêu lần chạy. Hai bên dùng chung từ khoá mặc định, có thể đặt khác nhau; nhập như Search (không phân biệt hoa thường, có công tắc regex).
- Mỗi bên chọn Log Space và lần chạy từ danh sách (giờ bắt đầu, độ dài, số dòng, có ERROR hay không). Mặc định: bên phải là lần chạy gần nhất có ERROR, bên trái là lần chạy gần nhất không có ERROR.
- Ghép dòng như git diff: hai dòng là "cùng một dòng" khi cùng Source File và cùng message sau khi thay số, ID, hex, UUID và thời gian bằng chỗ trống; ghép theo thứ tự, Δt tính từ dòng bắt đầu chỉ để hiển thị.
- Màn hình: một dòng "Khác nhau từ +Δt", hai bên theo hàng, đỏ là dòng chỉ có ở một bên, vàng là phần giá trị khác, dòng giống nhau gập lại.
- Thao tác: Chỗ khác tiếp/trước (N / ⇧N), Chỉ hiện chỗ khác, Mở dòng (⏎, mở hoặc dùng lại tab của Log Space tại dòng đó), Đổi bên.
- Mỗi bên lấy các dòng qua Filter của Log Space đó, tối đa 10.000 dòng. Bên Live là ảnh chụp lúc mở, có nút "Có dòng mới · Cập nhật".
- Tab Compare không có dòng trên sidebar, giữ qua lần khởi động lại, đóng khi một Log Space của nó bị xoá và quay lại khi hoàn tác.
- Ngoài phạm vi: so hai request trong log chạy đồng thời (cần Follow ID), so hơn hai bên, sửa log.

## Capabilities

### New Capabilities
- `log-compare`: lần chạy và từ khoá bắt đầu, mở và chọn hai bên, ghép dòng, hiển thị khác biệt, thao tác, giới hạn, bên Live, vòng đời tab Compare.

### Modified Capabilities
<!-- none -->

## Impact

- Module mới `crates/log_core/src/compare.rs` (chia lần chạy, chuẩn hoá message, ghép theo thứ tự) có test thuần, không cần UI.
- Module mới `crates/log_nsh/src/compare/` (tab, view hai bên, hộp chọn).
- `crates/log_nsh/src/state.rs`: thêm loại tab Compare bên cạnh tab Log Space/File View; `saved.rs` lưu tab Compare.
- Menu chuột phải của Log Space trên sidebar và của tab: "Compare…". Command Palette: "Compare: New…", "Compare: Next Difference" (N), "Compare: Previous Difference" (⇧N).
- `CONTEXT.md`: thuật ngữ Compare, Run, Start Keyword; một ADR.
