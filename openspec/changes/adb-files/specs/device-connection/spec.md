## MODIFIED Requirements

### Requirement: Chọn thứ để đọc ở Device không có Device Files
Tab của Device Serial, Telnet hoặc Browser đã kết nối SHALL hiện, ở chỗ của Shell và Device Files, đúng một phần chọn thứ để đọc theo Connection Type. Thanh dưới SHALL cho chọn Log Space (Live Log Space mới đặt tên theo Device, hoặc một Live Log Space đang mở của cùng Device) và có Follow. Không có "Open a copy". Device ADB có Device Files và Device Shell như SSH (spec adb-device), nên SHALL NOT hiện phần này.
- Serial: cổng của Device, vài dòng cuối nó in ra, và Follow.
- Telnet: ô lệnh, danh sách gồm Log Command và các lệnh gần đây, vài dòng cuối của lệnh đang chọn, và Follow.
- Browser: danh sách tab và ô URL Pattern (xem spec browser-console).

#### Scenario: Telnet
- **WHEN** "router-old" đã kết nối với Log Command `logread -f`, và người dùng mở tab của nó
- **THEN** tab hiện ô lệnh với `logread -f`, vài dòng cuối của nó và nút Follow, không có Shell hay dock

#### Scenario: ADB có Files
- **WHEN** "pixel-7" đã kết nối và người dùng mở tab của nó
- **THEN** tab hiện Device Files với `logcat` ở dòng đầu bên cạnh Device Shell, không có phần chọn thứ để đọc
