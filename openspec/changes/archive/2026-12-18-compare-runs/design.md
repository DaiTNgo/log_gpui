## Context

Thiết kế giao diện đã qua hai vòng trên canvas đề xuất (artboard P6): bản đầu bị chê quá nhiều thông tin; bản gọn được chấp nhận. Follow ID đã gác lại, nên không xác định được dòng nào thuộc một request trong log chạy đồng thời; thay vào đó người dùng đề xuất chia log bằng một từ khoá bắt đầu.

## Goals / Non-Goals

**Goals:**
- Trả lời "bắt đầu khác từ đâu" ngay khi mở.
- Đi qua từng chỗ khác bằng một phím, và nhảy sang log gốc rồi quay lại tab Compare.
- Không tốn tài nguyên quá mức với log lớn.

**Non-Goals:**
- Tách request trong log chạy đồng thời; so ba bên; căn theo giờ thật.

## Decisions

1. **Lần chạy = từ dòng khớp từ khoá tới trước dòng khớp kế tiếp.** Không cần từ khoá kết thúc: đơn giản, và hợp với log tuần tự (app khởi động, job, test case, boot). Tìm dòng khớp dùng đúng bộ so của Search (rule 7, 8, regex switch) để người dùng không phải học cú pháp mới.
2. **Chuẩn hoá message bằng một danh sách thay thế cố định**: UUID, hex ≥ 8 ký tự, số (kể cả thập phân và đơn vị ms/s), thời gian → `∅`. Khoá ghép = (Source File, LEVEL-độc lập, message đã chuẩn hoá). LEVEL không vào khoá để "INFO bên này, ERROR bên kia" vẫn ghép được và được báo là khác LEVEL.
3. **Ghép theo thứ tự bằng Myers diff trên khoá** (như git diff). Thay cho: căn theo Δt — hỏng khi hai lần chạy khác tốc độ, và đã bỏ nút chọn kiểu căn.
4. **Chỗ khác (cho N/⇧N)** = khối dòng chỉ có ở một bên, hoặc cặp ghép được nhưng khác LEVEL; các hàng khác nhau nằm liền nhau (khối một bên rồi cặp khác LEVEL) gộp thành một chỗ khác, để N đi qua một vùng một lần. Giá trị khác (`cart=52` vs `cart=31`) chỉ tô vàng, không là chỗ khác, vì gần như dòng nào cũng khác số.
5. **"Khác nhau từ +Δt"** = Δt của dòng đầu tiên thuộc chỗ khác đầu tiên, tính từ dòng bắt đầu của bên có dòng đó; kèm tóm tắt một dòng ("vnpay 200 chỉ có bên trái").
6. **Giới hạn 10.000 dòng mỗi bên, sau Filter.** Myers O((N+M)·D) đủ nhanh ở cỡ này; vượt thì cắt và báo "Đã cắt ở 10.000 dòng — thu hẹp Filter". Đã đo (task 2.4, `tests/compare_runs.rs`, bản `test` của dự án, 2026-12-18): 10.000 × 10.000 dòng khác nhau hoàn toàn mất 0,24 giây; một nửa số dòng khác mất 0,12 giây; hai lần chạy giống hệt hoặc lệch 2% mất 3 ms. Giữ nguyên 10.000. Myers chạy ở không gian tuyến tính (tìm điểm giữa của đường đi rồi chia đôi), nên bộ nhớ chỉ cỡ N + M.
7. **Bên Live là ảnh chụp.** Hai bên tự xếp lại khi đang đọc thì không theo dõi được. Nút "Có dòng mới · Cập nhật" tính lại.
8. **Tab Compare là một loại tab thứ ba** (cạnh Log Space và File View), mang: hai cặp (Log Space, từ khoá, chỉ số lần chạy), trạng thái gập và chỗ khác đang chọn. Không có dòng sidebar vì nó là cách xem, không phải log.
9. **Danh sách lần chạy biết "có ERROR" nhờ LEVEL đã parse**; tính khi mở hộp chọn, chạy nền như Search (rule 42).

10. **Source File vào khoá chỉ khi Log Space có từ hai tệp.** Log Space một tệp thì tên tệp là hằng số; còn khi so hai Log Space (`checkout-ok.log` với `checkout-prod.log`) tên tệp khác nhau nên không dòng nào ghép được. Từ hai tệp thì tên tệp phân biệt được dòng của `api.log` với `db.log` nên vào khoá.
11. **Một dòng của hàng** là `payload()` của dòng (cột MESSAGE), và là cả dòng khi không đọc được payload.

## Risks / Trade-offs

- [Log chạy đồng thời: một lần chạy lẫn dòng của request khác] → ghi rõ trong hộp chọn; so từng request chờ Follow ID.
- [Chuẩn hoá quá tay làm hai dòng khác nhau thành "giống"] → danh sách thay thế cố định và có test; chỉ tô vàng chứ không ẩn phần khác.
- [Từ khoá không khớp dòng nào] → hộp chọn ghi "Không có dòng nào chứa …", không mở Compare.
- [Log Space bên kia đang Dormant] → đọc nó (như chọn tab) trước khi tính, có tiến độ.

## Open Questions

- Có cần cho người dùng thêm mẫu chuẩn hoá riêng (ví dụ mã đơn hàng dạng chữ) không? Đề xuất: chưa, chờ phản hồi.
- Nhớ từ khoá bắt đầu theo Log Space để lần sau điền sẵn? Đề xuất: có, giữ cùng Log Space.
