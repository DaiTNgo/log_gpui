## MODIFIED Requirements

### Requirement: Dòng không có timestamp riêng
Hệ thống SHALL giữ dòng tiếp nối (ví dụ stack trace) đi liền ngay sau dòng cha. Dòng nằm trước timestamp đầu tiên của một file SHALL lấy timestamp đầu tiên của file đó. File không có timestamp nào SHALL được xếp sau mọi dòng khác và SHALL được gắn cờ "No timestamps", trừ Local Live File đang Follow.

Một Local Live File đang Follow mà không có timestamp nào được nhận ra SHALL dùng Arrival Time: mỗi dòng mới SHALL lấy giờ lúc app đọc được nó, và các dòng đã có trong file lúc bắt đầu Follow SHALL lấy giờ bắt đầu Follow. Arrival Time SHALL được dùng để xếp dòng trên timeline, cho Time Range, Go to Time và Time Delta, và SHALL được hiện ở ô TIMESTAMP bằng chữ nghiêng (muted) để phân biệt với giờ ghi trong file. Text của dòng SHALL NOT bị đổi. File như vậy SHALL NOT có cờ "No timestamps"; nó SHALL có cờ "Arrival time" trên sidebar. Arrival Time của một dòng SHALL NOT đổi khi tab rời đi rồi quay lại.

#### Scenario: Stack trace
- **WHEN** `api.log` có dòng lỗi lúc 10:00:01 kèm 5 dòng stack trace, và `worker.log` có dòng lúc 10:00:01.500
- **THEN** 5 dòng stack trace hiện ngay sau dòng lỗi, trước dòng của `worker.log`

#### Scenario: File không có timestamp
- **WHEN** Log Space có `notes.txt` không parse được timestamp nào
- **THEN** các dòng của `notes.txt` nằm cuối canvas, và `notes.txt` hiện cờ "No timestamps" trên sidebar

#### Scenario: Output của chương trình xen với log khác
- **WHEN** Live Log Space theo `flutter.log` (không có timestamp) và `api.log` (có timestamp), `api.log` có dòng lúc 10:00:01, rồi `flutter.log` được ghi thêm dòng "Hot reload" lúc 10:00:02 theo đồng hồ máy này, rồi `api.log` có dòng lúc 10:00:03
- **THEN** dòng "Hot reload" hiện giữa hai dòng của `api.log`, ô TIMESTAMP của nó ghi 10:00:02 bằng chữ nghiêng, và `flutter.log` có cờ "Arrival time"

#### Scenario: Dòng có sẵn lúc bắt đầu Follow
- **WHEN** `flutter.log` đã có 200 dòng không có timestamp, và người dùng Follow nó lúc 10:05:00
- **THEN** 200 dòng đó có Arrival Time 10:05:00 và giữ thứ tự trong file

#### Scenario: Quay lại tab
- **WHEN** dòng "Hot reload" có Arrival Time 10:00:02, người dùng chuyển sang tab khác tới khi tab cũ thành Dormant, rồi quay lại
- **THEN** dòng "Hot reload" vẫn có Arrival Time 10:00:02
