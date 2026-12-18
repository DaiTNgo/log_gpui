## MODIFIED Requirements

### Requirement: Thứ tự file trong Log Space
Hệ thống SHALL sắp file trong mỗi Log Space theo thứ tự thêm vào (mặc định) hoặc theo tên, chọn qua "Sort files by" trong menu chuột phải. Người dùng SHALL kéo thả được một file trong danh sách file của Log Space tới chỗ khác. Khi đó "Sort files by" SHALL thành "Custom". Một Rotation Chain SHALL được kéo như một khối, và các file trong chain SHALL NOT kéo riêng được, vì thứ tự trong chain theo chiều đánh số của nó. Thứ tự này SHALL được dùng cho sidebar, cho Row Order File và Auto, khi hai dòng trùng timestamp, và cho thứ tự liệt kê file ở mọi nơi khác. Thứ tự Custom SHALL được lưu cùng Log Space.

#### Scenario: Đổi sang theo tên
- **WHEN** Log Space thêm `worker.log` trước rồi `api.log`, và người dùng chọn "Sort files by → Name"
- **THEN** sidebar liệt kê `api.log` trước `worker.log`

#### Scenario: Kéo thả
- **WHEN** Log Space có `api.log`, `worker.log`, Row Order là File, và người dùng kéo `worker.log` lên trên `api.log`
- **THEN** các row của `worker.log` đứng trước các row của `api.log`, và "Sort files by" hiện "Custom"

#### Scenario: Kéo một Rotation Chain
- **WHEN** Log Space có chain `app.log.1`, `app.log` và file `worker.log`, và người dùng kéo `app.log` xuống dưới `worker.log`
- **THEN** cả `app.log.1` và `app.log` cùng xuống dưới `worker.log`, theo thứ tự cũ trong chain
