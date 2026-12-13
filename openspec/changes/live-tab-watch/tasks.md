## 1. Kiểm chứng

- [ ] 1.1 Kiểm tra Remote Command (`journalctl -f`, `adb logcat`) khi tab bị rời: lệnh còn chạy không, dòng ra trong lúc đó có được giữ không; ghi kết quả và quyết định vào design.md (Open Questions)
- [ ] 1.2 Đo chi phí `stat` gom theo Device mỗi 5 giây với 10 tab mở trên 3 Device (sshd local)
- [ ] 1.3 Viết ADR "Hidden Live tabs read nothing; Watch is opt-in"; sửa CONTEXT.md: rule 44 thêm ngoại lệ Watch, thuật ngữ Watch và New Lines Sign

## 2. Dấu có dòng mới

- [ ] 2.1 Ghi kích thước mỗi file khi tab bị rời
- [ ] 2.2 Nhịp 5 giây cho tab đang mở không được xem: `stat` gom mọi Remote File của một Device; kích thước đĩa cho Local Live File
- [ ] 2.3 Dấu trên tab; mất khi xem; test headless với Device giả

## 3. Watch

- [ ] 3.1 Cờ Watch trên tab; tab Watch giữ reader và Line Index khi bị rời, không vào Warm/Dormant
- [ ] 3.2 Bật/tắt từ menu chuột phải tab và nút status bar; giới hạn 3 với thông báo
- [ ] 3.3 Đếm ERROR theo LEVEL từ lần xem cuối; về 0 khi xem
- [ ] 3.4 `saved.rs`: lưu Watch theo tab; đóng tab thì xoá
- [ ] 3.5 Test: Watch đọc khi không xem; giới hạn 3; đóng tab trả kết nối; số ERROR

## 4. Dấu trên tab

- [ ] 4.1 Một chỗ dấu cố định bên trái tên; thứ tự ưu tiên Compare > Watch > có dòng mới > Live; không đổi độ rộng tab
- [ ] 4.2 Chạy test của các module đã đổi; GUI smoke: hai tab Live, một bật Watch
