## 1. Tài liệu

- [ ] 1.1 Viết ADR "The app runs no command on this computer; program output is followed through a file" (thay ADR-0027 cho máy này, ghi lý do: shell theo từng hệ điều hành, stdin của `flutter run`, rủi ro agent)
- [ ] 1.2 `CONTEXT.md`: thêm This Computer và Arrival Time; bỏ Local Command; sửa Live Log Space, Live Window, Remote Cache, Watch, Terminal cho khỏi nhắc Local Command

## 2. Arrival Time (log_core)

- [ ] 2.1 `SourceEvent::Append` mang giờ đến (ms) của lô; `LocalFileSource` đặt giờ lúc đọc lô, và giờ bắt đầu Follow cho lô đầu
- [ ] 2.2 Quyết định chế độ Arrival Time cho mỗi Generation ở lô đầu (không dòng nào có giờ theo Log Format); giữ chế độ đó cho cả Generation
- [ ] 2.3 Bảng Arrival Time `(dòng đầu, số dòng, ms)` theo Generation; `LineMetas` lấy timestamp từ bảng thay cho `cur_ts`/`NO_TIME` khi Generation ở chế độ Arrival Time; dựng lại Line Index (Dormant) vẫn lấy từ bảng
- [ ] 2.4 Test: file không có giờ xen với file có giờ theo giờ đến; dòng có sẵn lấy giờ bắt đầu Follow; stack trace trong file có giờ vẫn đi với dòng cha; giờ giữ qua dựng lại Line Index

## 3. Encoding (log_core)

- [ ] 3.1 Nhận BOM UTF-16 (`FF FE`, `FE FF`) ở đầu file local: không index, trả trạng thái "UTF-16" cho UI
- [ ] 3.2 Bỏ qua BOM UTF-8 ở offset 0 trong `index/indexing.rs` và `live/splitter.rs`
- [ ] 3.3 Test: file UTF-16 không ra dòng nào và báo trạng thái; BOM UTF-8 không có trong text dòng đầu và offset dòng đầu đúng

## 4. Giao diện (log_nsh)

- [ ] 4.1 Dock Devices: dòng This Computer ở đầu (tên theo `os_words`), không chấm trạng thái, ẩn khi ô lọc không khớp; bấm hoặc double click mở bộ chọn ở phần máy này với Follow bật; tooltip; dock trống vẫn có dòng này trên "No Devices yet"
- [ ] 4.2 Menu chuột phải của This Computer chỉ có "Follow output of a program…"
- [ ] 4.3 Hộp "Follow output of a program…": ô đường dẫn (mặc định `<Project>/logs/program.log` hoặc `~/logs/program.log`), lệnh mẫu theo hệ điều hành có nút Copy, câu gợi ý về output bị giữ, nút Follow gọi thẳng Follow local kể cả khi file chưa có; thử lệnh mẫu Windows trên PowerShell 5.1 và 7 (in ra console, ghi UTF-8) rồi chốt chữ
- [ ] 4.4 Mục "Follow output of a program…" trong phần máy này của bộ chọn
- [ ] 4.5 "Browse this Mac…" theo công tắc Open/Follow: Follow thì Follow local các file đã chọn vào đích đang chọn hoặc Live Log Space mới
- [ ] 4.6 Tab ghi "Waiting for <đường dẫn>" khi file chưa có
- [ ] 4.7 Ô TIMESTAMP hiện Arrival Time bằng chữ nghiêng (muted); cờ "Arrival time" trên sidebar có tooltip nói độ chính xác
- [ ] 4.8 File UTF-16 hiện "This file is UTF-16" kèm cách ghi lại bằng UTF-8

## 5. Kiểm tra

- [ ] 5.1 Chạy test của các module đã đổi (`live`, `index`, `parser`, `devices`, `picker`) bằng `cargo test --test <name>`, không `cargo build`
- [ ] 5.2 GUI smoke: double click This Mac → Follow `flutter.log` chưa có → chạy lệnh mẫu trong Terminal → dòng hiện với Arrival Time, xen với một file có giờ
