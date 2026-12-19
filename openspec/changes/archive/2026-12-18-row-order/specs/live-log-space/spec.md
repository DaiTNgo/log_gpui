## ADDED Requirements

### Requirement: Dòng cũ đọc thêm khi Received
Khi Row Order là Received, các dòng Load more đọc thêm và các Generation cũ đọc từ Rotated File SHALL được đặt thành một khối ở đầu list, trên mọi row đã có. Trong khối, các dòng SHALL theo thứ tự của file, và Generation cũ hơn SHALL đứng trên. Các row đã có SHALL giữ nguyên thứ tự.

#### Scenario: Load more
- **WHEN** Row Order là Received, `prod-1:app.log` và `prod-2:worker.log` đang live, và người dùng chọn Load more cho `app.log`
- **THEN** các dòng cũ của `app.log` hiện thành một khối ở đầu list, theo thứ tự dòng của file, và các row đã có không đổi thứ tự

### Requirement: Copy as one file
Live Log Space SHALL có hành động "Copy as one file". Hành động này ghi mọi dòng mà Live Window đang giữ, theo thứ tự đang hiện và không áp Filter hay Quick Hide, vào một file duy nhất tên `<tên Log Space>-<giờ copy>.log` trong thư mục dữ liệu của app, rồi mở file đó trong một Static Log Space mới. Text của mỗi dòng SHALL giữ nguyên. Một file đi kèm ẩn SHALL ghi Source File của từng dòng. Khi đọc file copy, app SHALL dùng file đi kèm để Source Column vẫn ghi đúng Source File gốc. Row Order của Static Log Space mới SHALL là File, nên các row giữ đúng thứ tự đã copy.

#### Scenario: Giữ thứ tự và nguồn
- **WHEN** Live Log Space "api-prod" ở Received có 3 000 dòng của `prod-1:app.log` và `prod-2:worker.log` xen kẽ, Filter đang ẩn mức DEBUG, và người dùng chọn "Copy as one file"
- **THEN** Static Log Space mới có một file với đủ 3 000 dòng theo đúng thứ tự đang hiện, và Source Column ghi `prod-1:app.log` hoặc `prod-2:worker.log` cho từng dòng

#### Scenario: Mở bằng công cụ khác
- **WHEN** người dùng mở file copy bằng một trình soạn thảo
- **THEN** file chỉ chứa text gốc của các dòng, không có tiền tố nào thêm vào
