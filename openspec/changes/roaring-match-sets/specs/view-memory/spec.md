## ADDED Requirements

### Requirement: Memory của kết quả Search và Filter theo số dòng của view
Khi có Search hoặc Filter, memory mà view giữ cho tập dòng khớp SHALL NOT vượt quá **2 byte mỗi dòng của view**, dù có bao nhiêu dòng khớp. Giới hạn này tính riêng từng tập: Match của Search, dòng qua Filter, dòng Filter còn phải đọc, và hit của Focus Find. Nó cộng thêm vào giới hạn của requirement "Memory của một view đang mở theo số dòng".

#### Scenario: Search khớp gần mọi dòng
- **WHEN** người dùng Search `INFO` trên một Log Space 1 file 3.000.000 dòng, trong đó 2.900.000 dòng khớp, và Scan xong
- **THEN** memory của tập Match không quá 6MB

#### Scenario: Filter giữ một khoảng thời gian liền nhau
- **WHEN** người dùng đặt Time Range giữ 1.000.000 dòng liền nhau của một file 3.000.000 dòng
- **THEN** memory của tập dòng qua Filter không quá 6MB

#### Scenario: Search khớp thưa
- **WHEN** người dùng Search một id chỉ khớp 20 dòng trên một file 3.000.000 dòng
- **THEN** memory của tập Match không quá 64KB

### Requirement: Điều hướng Match không chậm đi trên view lớn
Nhảy tới Match kế tiếp hoặc trước đó, nhảy tới Match gần nhất sau dòng đang chọn, và hiện vị trí Match hiện tại trên tổng số SHALL mỗi thao tác xong trong dưới 1 ms trên một view 100.000.000 dòng, cả khi khớp dày lẫn khớp thưa.

#### Scenario: Nhảy Match trên file rất lớn
- **WHEN** một view có 100.000.000 dòng, 50.000.000 dòng là Match, và người dùng nhấn Match kế tiếp
- **THEN** dòng được chọn đổi sang Match kế tiếp, vị trí hiện "k / 50.000.000" đúng, và thao tác tra cứu mất dưới 1 ms

### Requirement: Probe đo memory của tập kết quả
`examples/view_memory_probe.rs` SHALL báo thêm memory của tập kết quả cho ba trường hợp: Search khớp dày, Search khớp thưa, và Filter giữ một khoảng liền nhau. Probe SHALL báo vượt giới hạn của requirement "Memory của kết quả Search và Filter theo số dòng của view" nếu có.

#### Scenario: Chạy probe có Search và Filter
- **WHEN** người phát triển chạy `cargo run --release --example view_memory_probe`
- **THEN** probe in ra memory của từng tập kết quả theo byte mỗi dòng của view, và báo vượt giới hạn nếu có
