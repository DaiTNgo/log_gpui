## Context

Rule 44: chỉ tab đang mở đọc; rời tab thì ngừng đọc ngay, Line Index giữ trong Warm Tab Budget rồi thành Dormant. Live Log Space giữ kết nối tới Device khi tab chỉ bị rời, và trả kết nối khi tab cuối đóng. Remote Cache chỉ sống khi còn tab mở hiển thị file.

Chưa rõ: Remote Command (`adb logcat`, `journalctl -f`) có mất dòng khi tab bị rời không — với file, dòng vẫn ở trên máy và được đọc bù khi quay lại; với lệnh, phần ra trong lúc không đọc có thể mất.

## Goals / Non-Goals

**Goals:**
- Người dùng thấy tab nào có dòng mới mà gần như không tốn tài nguyên.
- Người trực ca giữ được tối đa vài tab tiếp tục đọc và thấy số ERROR mới.
- Không có gì chạy ngầm mà người dùng không bật và không thấy.

**Non-Goals:**
- Đếm ERROR cho tab không bật Watch (phải đọc và parse).
- Thông báo ra ngoài app.

## Decisions

1. **"Có dòng mới" dựa vào kích thước file, không đọc nội dung.** Remote File: `stat` qua kết nối đã giữ, mỗi 5 giây, chỉ cho tab đang mở (không phải tab đã đóng). Local Live File: kích thước trên đĩa. Remote Command: không có kích thước — dấu không áp dụng, trừ khi task 1.1 cho thấy lệnh vẫn chạy và có bộ đệm. Thay cho: đọc tiếp nhưng không parse — vẫn tốn mạng và đĩa.
2. **Watch = tab không bao giờ "bị rời" về mặt đọc.** Tab bật Watch giữ reader và Line Index như tab đang mở, không bị Warm Tab Budget đẩy thành Dormant. Đơn giản hơn một đường đọc riêng cho chế độ nền.
3. **Đếm ERROR theo LEVEL đã parse**, của các dòng đến sau lần cuối tab được xem; về 0 khi xem tab.
4. **Giới hạn 3 tab Watch.** Mỗi tab Watch tốn như một tab đang mở; 3 giữ trần tài nguyên rõ ràng. Bật cái thứ tư: thông báo "Đã đủ 3 tab Watch", không bật. Con số chưa đo; nếu đo thấy rẻ có thể thành cài đặt.
5. **Một dấu mỗi tab, theo ưu tiên.** Giữ tab strip gọn (bài học từ bản Compare đầu bị chê rối).

## Risks / Trade-offs

- [`stat` mỗi 5 giây trên nhiều tab, nhiều Device] → một lệnh `stat` gom mọi file của một Device mỗi nhịp; chỉ cho tab đang mở.
- [Tab Watch giữ bộ nhớ ngoài Warm Tab Budget] → giới hạn 3; Settings › Memory ghi rõ tab Watch không tính vào Warm Tab Budget.
- [Dòng dài ra do ghi lại (rewrite) chứ không phải dòng mới] → dấu có thể báo sai; chấp nhận, vì mở tab ra sẽ thấy Break.

## Open Questions

- Remote Command khi tab bị rời: lệnh còn chạy không, dòng có mất không? (task 1.1) Nếu mất dòng, có nên cho Remote Command luôn đọc khi tab còn mở, như Watch tự động?
- Số ERROR có nên tính cả dòng bị Filter của tab loại ra không? Đề xuất: tính theo LEVEL, bỏ qua Filter.
