## 1. Quyết định

- [ ] 1.1 Viết ADR "Compare two runs split by a start keyword, matched like git diff"; thêm Compare, Run, Start Keyword vào CONTEXT.md

## 2. Lõi (log_core, test thuần)

- [ ] 2.1 `compare.rs`: chia lần chạy theo từ khoá dùng bộ so của Search; test lặp, không khớp, dòng trước lần khớp đầu
- [ ] 2.2 Chuẩn hoá message (UUID, hex ≥ 8, số kèm đơn vị, thời gian); test từng loại và trường hợp không được gộp nhầm
- [ ] 2.3 Myers diff trên khoá (Source File, message chuẩn hoá); xác định chỗ khác (khối một bên, khác LEVEL) và phần giá trị khác trong cặp; test
- [ ] 2.4 Đo thời gian với 10.000 × 10.000 dòng; chỉnh giới hạn nếu cần và ghi số đo vào design.md

## 3. Tab và hộp chọn (log_nsh)

- [ ] 3.1 Loại tab Compare trong `state.rs`; lưu/đọc trong `saved.rs`; đóng khi xoá Log Space, mở lại khi hoàn tác
- [ ] 3.2 Hộp chọn: hai bên, từ khoá (chung mặc định), regex, danh sách lần chạy có dấu ERROR, mặc định cặp hợp lý; nhớ từ khoá theo Log Space
- [ ] 3.3 "Compare…" trên menu chuột phải sidebar và tab; Command "Compare: New…"

## 4. View

- [ ] 4.1 Dòng "Khác nhau từ +Δt"; hai bên theo hàng; đỏ/vàng; gập từ 3 hàng giống; chú thích
- [ ] 4.2 N/⇧N với bộ đếm; Chỉ hiện chỗ khác; Đổi bên; Mở dòng dùng lại tab Log Space
- [ ] 4.3 Cắt 10.000 dòng và thông báo; bên Live chụp lúc mở, "Có dòng mới · Cập nhật"

## 5. Kiểm tra

- [ ] 5.1 Chạy test của compare và các module đã đổi
- [ ] 5.2 GUI smoke: một Log Space có 3 lần chạy, so #2 với #3, N tới chỗ khác, ⏎ rồi quay lại tab Compare
