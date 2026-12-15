## Context

Rule 44: chỉ tab đang mở đọc; rời tab thì ngừng đọc ngay, Line Index giữ trong Warm Tab Budget rồi thành Dormant. Live Log Space giữ kết nối tới Device khi tab chỉ bị rời, và trả kết nối khi tab cuối đóng. Remote Cache chỉ sống khi còn tab mở hiển thị file.

Chưa rõ: Remote Command (`adb logcat`, `journalctl -f`) có mất dòng khi tab bị rời không — với file, dòng vẫn ở trên máy và được đọc bù khi quay lại; với lệnh, phần ra trong lúc không đọc có thể mất.

Code hiện tại (đọc ngày 2026-12-15) chưa làm theo rule 44: `live/mod.rs` `tick` đọc và build lại mọi Live Log Space còn tab mở, được xem hay không, và chỉ dừng khi đóng tab cuối. Warm Tab Budget mới có trong Settings, chưa được dùng; chưa có Warm/Dormant. Nhóm 0 của tasks.md làm cho rule 44 thành đúng trước, theo spec đã có của change `memory-budget`; Watch chỉ có nghĩa sau đó.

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
6. **Agent Tab không phải ngoại lệ của rule 44; Watch là ngoại lệ duy nhất.** Change `agent-group-mcp` (đã merge) cho Log Space còn Agent Tab luôn được đọc, tới 32 tab, trái với quyết định 2026-12-13. Người dùng chốt ngày 2026-12-15: Agent Tab đọc khi được xem hoặc trong lúc một lời gọi MCP chạy trên nó; lời gọi tới tab Warm/Dormant đọc bù rồi mới trả về (tool vốn chờ tới khi xong); nghe liên tục thì agent bật Watch qua `watch` của `open_tab`, chung giới hạn 3. `View` của Agent Tab sống tách khỏi việc đọc nên được giữ nguyên. Thay cho: Agent Tab là Watch tự động (nhanh hơn, nhưng là thứ chạy ngầm người dùng không bật). Thay cho: giới hạn Watch riêng cho agent (chờ số đo ở task 1.2 và task 9.3 của `agent-group-mcp`).

7. **Remote Command đọc khi tab còn mở, được xem hay không** (người dùng chốt ngày 2026-12-15, phương án (a)). Lệnh không có file để đọc bù: ngừng đọc là tắt lệnh và mất dòng; giữ lệnh chạy mà không đọc thì kênh SSH đầy và lệnh bị chặn khi ghi, có thể treo chương trình tự in log. Nên một Live Log Space có Remote Command là ngoại lệ thứ hai của rule 44, tự động: cả Log Space (mọi file của nó, vì chung một timeline) tiếp tục đọc khi còn tab mở, như tab Watch, và không thành Warm/Dormant. Nó không tính vào giới hạn 3 tab Watch, không có công tắc Watch để tắt (tắt là mất dòng), và tab hiện dấu Watch với tooltip nói vì sao, để người dùng thấy nó chạy; đóng tab là cách dừng. Agent Tab trên Log Space như vậy cũng đọc giữa các lời gọi. Thay cho: (b) tắt lệnh khi rời tab và chạy lại từ thời gian dòng cuối — mất dòng với lệnh không nhận thời gian (`tail -f | grep`, chương trình tự in ra), và mỗi loại lệnh cần cách nối tiếp riêng.

## Risks / Trade-offs

- [`stat` mỗi 5 giây trên nhiều tab, nhiều Device] → một lệnh `stat` gom mọi file của một Device mỗi nhịp; chỉ cho tab đang mở.
- [Tab Watch giữ bộ nhớ ngoài Warm Tab Budget] → giới hạn 3; Settings › Memory ghi rõ tab Watch không tính vào Warm Tab Budget.
- [Dòng dài ra do ghi lại (rewrite) chứ không phải dòng mới] → dấu có thể báo sai; chấp nhận, vì mở tab ra sẽ thấy Break.
- [File rotate hoặc bị cắt trong lúc tab bị rời] → file mới thường ngắn hơn lúc rời, nên "dài hơn" không báo dù có dòng mới. Xem Open Question về dấu.
- [Nhóm 0 đổi hành vi mà các test hiện có đang dựa vào] → task 0.6 sửa các test giả định tab không được xem vẫn đọc.

## Open Questions

- ~~Remote Command khi tab bị rời~~: đã chốt (a), xem Decision 7.
- ~~Nhiều Log Space có Remote Command~~: không đặt trần riêng (người dùng chốt 2026-12-15). Mỗi tab như vậy là do người dùng mở, và đóng tab là dừng.
- **Dấu "có dòng mới" khi file rotate hoặc bị cắt**: đề xuất báo khi kích thước khác lúc rời hoặc thời điểm sửa (mtime) mới hơn, thay vì chỉ "dài hơn".
- **Live Glob khi tab bị rời**: theo dõi glob ngừng cùng việc đọc (task 0.1). Một file mới khớp glob trong lúc rời có làm hiện dấu "có dòng mới" không? Đề xuất: có, bằng cách `stat` cả thư mục của glob trong cùng nhịp 5 giây. Tab Watch thì glob vẫn quét như đang xem.
- **Pause trên tab Watch**: tab Watch đang Pause có đếm ERROR không? Đề xuất: không; Pause là "không nhận dòng mới", số ERROR chỉ tính dòng đã vào view.
- **LEVEL nào là ERROR**: chỉ ERROR, hay cả FATAL, CRITICAL, EMERG/ALERT/CRIT của syslog? Đề xuất: mọi LEVEL từ ERROR trở lên theo thứ tự LEVEL của Log Format.
- Số ERROR có nên tính cả dòng bị Filter của tab loại ra không? Đề xuất: tính theo LEVEL, bỏ qua Filter.
