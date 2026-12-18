# time-gap-mark Specification

## Purpose
TBD - created by archiving change main-view-navigation. Update Purpose after archive.
## Requirements
### Requirement: Dấu khoảng lặng trong Main View
Khi một dòng có timestamp riêng đến sau dòng có timestamp gần nhất phía trên nó trong Main View một khoảng lớn hơn ngưỡng Time Gap, Main View SHALL vẽ một dấu khoảng lặng ở mép trên của hàng đó: một vạch mảnh ngang và một nhãn ghi khoảng thời gian, bắt đầu từ Gutter. Dấu SHALL NOT là một hàng: nó SHALL NOT có số dòng, SHALL NOT đổi chiều cao của hàng, SHALL NOT là Match, SHALL NOT được chép, và SHALL NOT ảnh hưởng Filter. Trong Log Space nhiều file, dòng phía trên SHALL là dòng phía trên trong timeline gộp. Bottom View SHALL NOT vẽ dấu này.

#### Scenario: Vượt ngưỡng
- **WHEN** ngưỡng là 5 giây, dòng 40 có timestamp `10:00:00.100` và dòng 41 có `10:00:12.500`
- **THEN** hàng của dòng 41 có dấu khoảng lặng ghi "+12.4 s"

#### Scenario: Dưới ngưỡng
- **WHEN** ngưỡng là 5 giây, dòng 40 có `10:00:00.100` và dòng 41 có `10:00:03.000`
- **THEN** hàng của dòng 41 không có dấu

#### Scenario: Không phải hàng
- **WHEN** dòng 41 có dấu khoảng lặng và người dùng chọn dòng 40 đến 41 ở Gutter rồi Copy lines
- **THEN** text được chép là đúng hai dòng lưu, không có "+12.4 s"

#### Scenario: Bottom View
- **WHEN** dòng 41 có dấu khoảng lặng trong Main View và cũng được liệt kê trong Focus Tab đang mở
- **THEN** hàng của dòng 41 trong Bottom View không có dấu

### Requirement: Dòng không tính khoảng lặng
Continuation Line SHALL NOT có dấu khoảng lặng và SHALL bị bỏ qua khi tìm dòng phía trên để so. Late Line SHALL NOT có dấu khoảng lặng và cũng SHALL bị bỏ qua khi tìm dòng phía trên để so. Dòng có Break ngay phía trên SHALL NOT có dấu. Khi khoảng thời gian bằng 0 hoặc âm, dấu SHALL NOT được vẽ.

#### Scenario: Qua stack trace
- **WHEN** dòng 40 có `10:00:00`, các dòng 41 đến 60 là Continuation Line của nó, và dòng 61 có `10:00:20`, ngưỡng 5 giây
- **THEN** các dòng 41 đến 60 không có dấu, và dòng 61 có dấu "+20 s"

#### Scenario: Sau Break
- **WHEN** Live Log Space có Break "connection lost" ngay phía trên dòng 5 000, và dòng 5 000 đến sau dòng 4 999 ba phút
- **THEN** dòng 5 000 không có dấu khoảng lặng

#### Scenario: Đồng hồ lệch giữa hai file
- **WHEN** trong timeline gộp, dòng phía trên có timestamp muộn hơn dòng phía dưới
- **THEN** dòng phía dưới không có dấu

#### Scenario: Qua Late Line
- **WHEN** Row Order là Received, ngưỡng 5 giây, row 40 có `10:00:00`, row 41 là Late Line có `09:59:58`, và row 42 có `10:00:09`
- **THEN** row 41 không có dấu, và row 42 có dấu "+9 s" so với row 40

### Requirement: Định dạng nhãn khoảng lặng
Nhãn SHALL bắt đầu bằng "+" và SHALL ghi: dưới 60 giây theo giây, có một chữ số thập phân khi timestamp của file có phần nhỏ hơn giây (ví dụ "+12.4 s"), không có khi không (ví dụ "+12 s"); từ 60 giây đến dưới 1 giờ theo phút và giây ("+3 m 20 s"); từ 1 giờ đến dưới 1 ngày theo giờ và phút ("+2 h 05 m"); từ 1 ngày theo ngày và giờ ("+1 d 4 h").

#### Scenario: Phút và giây
- **WHEN** hai dòng liền nhau cách nhau 200 giây
- **THEN** nhãn ghi "+3 m 20 s"

#### Scenario: File chỉ có giây
- **WHEN** timestamp của file không có mili giây và hai dòng cách nhau 12 giây
- **THEN** nhãn ghi "+12 s"

### Requirement: Setting Time Gap
Trang Log View của Settings SHALL có Setting "Time Gap" là một số giây, mặc định 5, áp dụng cho cả app. Giá trị 0 SHALL tắt mọi dấu khoảng lặng. Đổi giá trị SHALL áp dụng ngay cho các view đang mở.

#### Scenario: Tắt
- **WHEN** người dùng đặt Time Gap thành 0
- **THEN** không hàng nào của Main View có dấu khoảng lặng

#### Scenario: Đổi ngưỡng áp dụng ngay
- **WHEN** dòng 41 đến sau dòng 40 đúng 12.4 giây, đang có dấu, và người dùng đổi Time Gap thành 30
- **THEN** dấu ở dòng 41 biến mất mà không cần mở lại Log Space

