## MODIFIED Requirements

### Requirement: Gộp dòng theo timestamp
Khi Row Order là Time, hệ thống SHALL hiện Parsed View của một Log Space bằng cách gộp dòng của mọi file và xếp tăng dần theo timestamp. Khi Row Order là Auto, mỗi Rotation Chain SHALL được nối thành một nguồn trước khi gộp. Hai dòng trùng timestamp SHALL theo thứ tự file của Log Space, rồi theo số dòng. Các Row Order khác SHALL theo requirement của riêng chúng trong `row-order`.

#### Scenario: Xen kẽ hai file
- **WHEN** Row Order là Time, `api.log` có dòng lúc 10:00:01 và 10:00:03, còn `worker.log` có dòng lúc 10:00:02
- **THEN** Parsed View hiện theo thứ tự 10:00:01 (`api.log`), 10:00:02 (`worker.log`), 10:00:03 (`api.log`)

#### Scenario: Trùng timestamp
- **WHEN** Row Order là Time, `api.log` đứng trước `worker.log` trong Log Space và cả hai có một dòng lúc 10:00:05
- **THEN** dòng của `api.log` hiện trước

### Requirement: Dòng mới khi tail
Khi một file Imported được ghi thêm dòng trong lúc đang mở và Row Order là Time hoặc Auto, hệ thống SHALL chèn dòng mới vào đúng vị trí theo timestamp. Khi Row Order là Received hoặc File, dòng mới SHALL được thêm sau các dòng đã có của file đó theo Row Order. Trong mọi trường hợp, hệ thống SHALL NOT làm nhảy vị trí người dùng đang đọc.

#### Scenario: Chèn vào giữa
- **WHEN** Row Order là Time, người dùng đang đọc quanh 10:05 và `worker.log` ghi thêm một dòng lúc 10:01
- **THEN** dòng mới nằm ở vị trí 10:01, và các dòng đang hiện trên màn hình không bị dịch đi

#### Scenario: Received
- **WHEN** Row Order là Received, người dùng đang đọc quanh 10:05 và `worker.log` ghi thêm một dòng lúc 10:01
- **THEN** dòng mới nằm ở cuối list, có dấu Late Line, và các dòng đang hiện trên màn hình không bị dịch đi
