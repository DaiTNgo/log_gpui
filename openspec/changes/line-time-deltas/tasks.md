## 1. Hàm dùng chung

- [x] 1.1 Hàm định dạng khoảng thời gian dùng chung với `main-view-navigation`: hai change làm song song nên cả hai thêm cùng một file độc lập `crates/log_nsh/src/duration_fmt.rs` (`mod duration_fmt;` trong `lib.rs`) với `pub fn format_duration(ms: i64, subsecond: bool) -> String`, giống hệt nhau để gộp không xung đột, kèm unit test ("12 ms", "12.4 s", "12 s", "3 m 20 s", "2 h 05 m", "1 d 4 h"). Không có dấu "+": nơi gọi tự thêm "+" hay "Δt "; khoảng âm có "−" (U+2212)
- [x] 1.2 Viết hàm lấy timestamp có hiệu lực của một dòng (Continuation Line trả timestamp của Parent Line), đọc từ Line Index

## 2. Δt ở status bar

- [x] 2.1 Viết hàm thuần: từ Line Selection trả về (số dòng, khoảng giữa timestamp nhỏ nhất và lớn nhất) hoặc không
- [x] 2.2 Trong `crates/log_nsh/src/status_bar.rs`, khi Line Selection có từ hai dòng, ghi "N lines · Δt …" ở chỗ số dòng; bỏ chọn thì trở lại như cũ
- [x] 2.3 Với vùng chọn rất lớn (hàng trăm nghìn dòng), không quét từng dòng trên UI thread: dùng dòng đầu và dòng cuối khi vùng chọn liền nhau trong một file, tính nền khi không

## 3. Dải Time trong Inspector

- [x] 3.1 Thêm khối dải Time phía trên `body` trong `crates/log_nsh/src/inspector.rs`, ngoài vùng text bôi được
- [x] 3.2 "Since previous line": lùi tới dòng có timestamp gần nhất (bỏ qua Continuation Line)
- [x] 3.3 "Since first line" cho Static Log Space; "Since last Break" cho Live Log Space từ `live::Info.breaks`
- [x] 3.4 Tìm nền dòng cùng MODULE phía trên: lùi theo khối, giới hạn 200 000 dòng, theo mẫu `palette_ui::jump_marked`
- [x] 3.5 Tìm nền dòng cùng Source File phía trên, chỉ khi Log Space có từ hai file
- [x] 3.6 Trạng thái "…" khi đang tìm và "none nearby" khi quá giới hạn; bỏ kết quả khi dòng hiện tại đã đổi
- [x] 3.7 Chỉ tìm khi Inspector đang hiện, và sau một khoảng trễ ngắn kể từ lần đổi dòng cuối
- [x] 3.8 Bấm một dòng của dải gọi `w.show_line(n)` với dòng mốc; dòng "…" và "none nearby" không bấm được
- [x] 3.9 Ẩn mốc không tồn tại; ẩn cả dải khi dòng không có timestamp và không có Parent Line
- [x] 3.10 Kiểm tra dải Time ở bốn chỗ đặt của Inspector (tab, split, nổi, cửa sổ riêng)

## 4. Test

- [x] 4.1 Unit test hàm Δt của vùng chọn: liền nhau, rời nhau, có Continuation Line, không dòng nào có timestamp
- [x] 4.2 Test status bar: hai dòng, một dòng, bỏ chọn
- [x] 4.3 Test dải Time ở Static một file: ba dòng đúng nhãn và số; dòng đầu tiên không có mốc
- [x] 4.4 Test Log Space nhiều file có "of this file"; file không có MODULE không có dòng theo module
- [x] 4.5 Test Live: "Since last Break", và không có dòng thứ tư khi chưa có Break
- [x] 4.6 Test bấm một dòng của dải thì dòng mốc thành dòng hiện tại
- [x] 4.7 Test "none nearby" bằng giới hạn nhỏ hơn trong test
- [x] 4.8 Test chọn hết text Inspector rồi ⌘C không chép dải Time
- [x] 4.9 Chạy các test của `log_nsh` liên quan (inspector, status bar, live), không chạy cả bộ

## 5. Tài liệu

- [x] 5.1 Sửa định nghĩa Inspector trong `CONTEXT.md`: thêm dải Time, giữ câu "the only place a line is read exactly as stored"
- [x] 5.2 Chạy `openspec validate line-time-deltas`
