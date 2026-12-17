## MODIFIED Requirements

### Requirement: Device ADB
Device ADB SHALL kết nối qua USB hoặc Wi-Fi qua adb server của máy này (spec `adb-device`), và SHALL được chọn được trong Add Device và "Connect with" như SSH, không còn mờ "not built yet". Settings của nó SHALL có: tên, serial, địa chỉ và cổng cho Wi-Fi (mặc định 5555, kèm ghi chú Wireless debugging đổi cổng mỗi lần bật), danh sách máy adb đang thấy với trạng thái (bấm một dòng điền serial), và "Pair with code…" cho Wireless debugging (Android 11+). Máy đang chờ cho phép USB debugging SHALL kèm lời nhắc mở khoá máy và cho phép. Mục Logcat SHALL giữ buffer mặc định (main, system, crash; có events, radio) và app mặc định theo tên package, là Device Variable `package` (spec `logcat`). Mỗi dòng Logcat SHALL giữ thời gian, level, tag, process id và thread id của chính nó.

#### Scenario: Máy chưa cho phép
- **WHEN** Galaxy Tab cắm USB nhưng chưa cho phép USB debugging cho máy này
- **THEN** danh sách máy trong Settings hiện nó là đang chờ cho phép USB debugging, và khi kết nối thì báo "Allow USB debugging on the device: unlock it and tap Allow" rồi chờ

#### Scenario: App mặc định
- **WHEN** người dùng gõ package `com.example.shop` trong mục Logcat của Settings "pixel-7", rồi theo dõi Logcat của nó từ tab Device
- **THEN** ô App của Logcat đã điền sẵn `com.example.shop`, và chỉ dòng của app đó được đọc

#### Scenario: ADB chọn được
- **WHEN** người dùng bấm Add Device và mở "Connect with"
- **THEN** ADB chọn được, Serial và Telnet vẫn mờ "not built yet"

### Requirement: Chọn thứ để đọc ở Device không có Device Files
Tab của Device Serial, Telnet, Browser hoặc ADB đã kết nối SHALL hiện, ở chỗ của Shell và Device Files, đúng một phần chọn thứ để đọc theo Connection Type. Thanh dưới SHALL cho chọn Log Space (Live Log Space mới đặt tên theo Device, hoặc một Live Log Space đang mở của cùng Device) và có Follow. Không có "Open a copy".
- Serial: cổng của Device, vài dòng cuối nó in ra, và Follow.
- Telnet: ô lệnh, danh sách gồm Log Command và các lệnh gần đây, vài dòng cuối của lệnh đang chọn, và Follow.
- Browser: danh sách tab và ô URL Pattern (xem spec browser-console).
- ADB: Logcat với các buffer để tick, ô App và vài dòng cuối nó sẽ đọc; ô lệnh với các lệnh gần đây và vài dòng cuối của lệnh đang chọn; mỗi thứ có Follow (xem spec adb-device và logcat).

#### Scenario: Telnet
- **WHEN** "router-old" đã kết nối với Log Command `logread -f`, và người dùng mở tab của nó
- **THEN** tab hiện ô lệnh với `logread -f`, vài dòng cuối của nó và nút Follow, không có Shell hay dock

#### Scenario: ADB
- **WHEN** "pixel-7" đã kết nối và người dùng mở tab của nó
- **THEN** tab hiện Logcat với main, system, crash đã tick, ô App, ô lệnh và nút Follow, không có Shell hay Device Files
