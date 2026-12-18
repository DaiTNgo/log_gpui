## MODIFIED Requirements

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
