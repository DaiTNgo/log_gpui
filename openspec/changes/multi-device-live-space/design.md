## Context

Live Log Space hiện gắn với đúng một nơi: các file local, hoặc Remote File/Remote Command trên một Device (spec `live-log-space`, L22). Kết nối, Remote Cache, Break "disconnected", status bar "Live · prod-2", và Terminal của space đều dựa vào giả định này. L8 nói thời gian từ các Device được so như được ghi, không chỉnh lệch giờ. Khi gộp nhiều Device, đồng hồ các máy lệch nhau vài trăm ms tới vài giây là chuyện thường, nên thứ tự "gửi rồi mới nhận" có thể bị đảo. Tempo cũng khuyên nới cửa sổ ±2s quanh một span vì lý do này.

Quyết định liên quan cùng ngày: giữ tab strip; chỉ tab đang mở mới đọc (rule 44), Watch là lựa chọn chủ động (change `live-tab-watch`).

## Goals / Non-Goals

**Goals:**
- Một Live Log Space theo file, glob và lệnh trên nhiều Device, trên một dòng thời gian.
- Người dùng sửa được lệch giờ giữa các Device bằng tay, thấy rõ dòng nào đã chỉnh, và xem lại được giờ gốc.
- Mỗi Device kết nối, rớt và nối lại độc lập.

**Non-Goals:**
- Tự đoán độ lệch giờ (căn theo một request ID): cần Follow ID, đã gác lại.
- Chỉnh timezone.
- Chạy lệnh trên máy này (Local Command đã bị bỏ ngày 2026-12-15).

## Decisions

1. **Đơn vị là source, không phải space.** Mỗi source (Remote File, Live Glob, Remote Command) mang Device của nó. Space giữ một bảng Device → { kết nối, độ lệch giờ }. Thay cho: mỗi Device một Live Log Space rồi "ghép view" — cách đó giữ nguyên code cũ nhưng mất Filter, Bookmark, Search chung.
2. **Một kết nối cho mỗi Device, dùng chung giữa các space.** Đã có: L29 và hub kết nối theo Device. Space chỉ tham chiếu; đóng tab cuối cùng dùng một Device thì trả kết nối như requirement "Đóng và mở lại tab" đang nói.
3. **Độ lệch giờ thuộc về cặp (Live Log Space, Device)**, không thuộc Device. Cùng một máy có thể cần độ lệch khác nhau trong hai space so với các máy khác nhau. Lưu theo space, giữ qua lần khởi động lại.
4. **Cộng độ lệch lúc xếp dòng, không sửa thời gian đã parse.** Giá trị TIMESTAMP gốc giữ nguyên trong Line Index; chỉ khoá sắp xếp của dòng thời gian, Time Range, Go to Time và Time Delta dùng thời gian đã chỉnh. "Giờ như trong file" chỉ đổi cách hiển thị và xếp lại theo giờ gốc. Đổi độ lệch thì xếp lại dòng thời gian của space (giống thêm/bỏ file).
5. **Bước 100 ms, khoảng ±1 giờ.** Đủ cho lệch NTP thường gặp; lệch hơn 1 giờ gần như chắc là timezone, ngoài phạm vi.
6. **Tên gợi ý `file@Device` chỉ khi trùng tên.** Giữ quy tắc tên hiện có (tên đã có thì thêm số) nhưng ưu tiên hậu tố Device vì nó nói được nhiều hơn "app 2.log".
7. **Terminal chạy trên Device của dòng đang chọn.** Khi không có dòng chọn, hỏi một lần, nhớ lựa chọn cho Terminal đó. Thay cho: một Terminal cho mỗi Device (Bottom View sẽ có nhiều Terminal, trái với "exactly one Terminal").
8. **File local trộn được với file trên Device** (sửa ngày 2026-12-15). Ban đầu change này giữ "không trộn local với Device". Quyết định mô hình Device ngày 2026-12-15 (`docs/research/devices-sources-commands-concept-model.md` §11) đưa máy này vào làm một nơi như Device ("This Computer"), nên không còn lý do tách. Nhu cầu thật: output của `flutter run` ghi ra file trên máy này, cạnh log backend trên server và Browser Console, trên một timeline. File local được nhóm dưới nơi "this computer", có độ lệch giờ như một Device. Terminal không chạy lệnh trên máy này: dòng của file local không chọn nơi chạy, và space chỉ có file local không có Terminal.

## Risks / Trade-offs

- [Nhiều kết nối cùng lúc khi mở tab] → chỉ tab đang mở đọc (rule 44); các Device kết nối song song, mỗi cái có trạng thái riêng trên Sources.
- [Xếp lại dòng thời gian khi đổi độ lệch tốn thời gian với space lớn] → chạy nền như đổi Log Format (rule 42), view vẫn đọc được; nút −/+ gom các lần bấm liên tiếp.
- [Bookmark và Marker gắn theo dòng, không theo thời gian] → không bị ảnh hưởng khi thứ tự đổi.
- [Session cũ có một Device cho cả space] → khi đọc, gán Device đó cho mọi source, độ lệch 0.
- [Người dùng quên đã đặt độ lệch] → độ lệch khác 0 luôn hiện cạnh TIMESTAMP và trong Sources.

## Migration Plan

Đọc session cũ như trên; không cần chuyển dữ liệu. Không có rollback riêng: session mới có nhiều Device sẽ không mở được bằng bản cũ (bản cũ bỏ qua source của Device thứ hai trở đi — cần kiểm tra lúc làm task 1.2).

## Open Questions

- Remote Command như `adb logcat` trên hai Device: dòng của Stream khác nhau có cần cột Stream ghi cả Device không?
- Có cần hiện độ lệch giờ trong Inspector của dòng không, hay ô TIMESTAMP là đủ?
