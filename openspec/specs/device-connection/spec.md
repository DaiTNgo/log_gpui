# device-connection Specification

## Purpose
Mỗi Device có đúng một Connection Type: SSH, ADB, Serial hoặc Telnet. Tab Device đổi theo kiểu đã chọn và chỉ giữ cách tới Device, không giữ danh sách file cần đọc (luật L27).

## Requirements

### Requirement: Chọn Connection Type trong tab Device
Tab Device SHALL có mục "Connect with" với bốn lựa chọn SSH, ADB, Serial, Telnet, và SHALL chỉ hiện các mục của kiểu đang chọn. Device mới SHALL mặc định là SSH; Device import từ `~/.ssh/config` SHALL là SSH. Đổi kiểu SHALL NOT tự kết nối hay theo dõi gì (luật L28), và Live Log Space đang đọc Device đó SHALL giữ các dòng đã có.

#### Scenario: Đổi sang ADB
- **WHEN** người dùng mở tab Device của "tv-box" và chọn ADB
- **THEN** các mục Address, Sign in, Route của SSH ẩn đi; mục Device (USB/Wi-Fi) và Logcat hiện ra; chưa có gì được kết nối

### Requirement: Device ADB
Device ADB SHALL kết nối qua USB hoặc Wi-Fi. Với USB, tab Device SHALL liệt kê các máy `adb devices` đang thấy, mỗi máy có tên, serial và trạng thái; máy "Unauthorized" SHALL kèm lời nhắc mở khoá máy và cho phép USB debugging. Với Wi-Fi, tab SHALL có địa chỉ, cổng (mặc định 5555) và "Pair with code…" cho Wireless debugging (Android 11+). Mục Logcat SHALL cho tick các buffer main, system, crash, events, radio (mặc định main, system, crash) và một ô package tuỳ chọn để chỉ đọc một app. Mỗi dòng Logcat SHALL giữ thời gian, level, tag và process của chính nó.

#### Scenario: Máy chưa cho phép
- **WHEN** Galaxy Tab cắm USB nhưng chưa cho phép USB debugging
- **THEN** danh sách hiện nó là "Unauthorized — allow on the device" và Test báo cần cho phép trên máy

#### Scenario: Chỉ một app
- **WHEN** người dùng gõ package `com.example.shop` rồi bấm ▶ ở "pixel-7"
- **THEN** chỉ các dòng Logcat của process app đó được theo dõi

### Requirement: Device Serial
Device Serial SHALL có cổng (chọn từ các cổng đang thấy), baud rate (mặc định 115200), data bits, parity, stop bits, flow control (mặc định 8N1, không flow control), kiểu xuống dòng (mặc định Auto) và bảng mã (mặc định UTF-8). Dòng không có thời gian SHALL lấy thời gian nhận được khi tuỳ chọn đó bật (mặc định bật), để dòng vẫn xếp được trên timeline cùng file khác. Khi cổng đang bị app khác mở, hệ thống SHALL báo cổng đang bận thay vì treo.

#### Scenario: Board không in giờ
- **WHEN** "board-01" in `boot ok` không kèm giờ lúc 10:42:07
- **THEN** dòng đó có thời gian 10:42:07 và nằm đúng chỗ trên timeline của Log Space

#### Scenario: Cổng bận
- **WHEN** một terminal khác đang mở `/dev/tty.usbserial-1410` và người dùng bấm ▶ ở "board-01"
- **THEN** hệ thống báo cổng đang bị app khác dùng và chưa tạo Live Log Space

### Requirement: Device Telnet
Device Telnet SHALL có host, cổng (mặc định 23), user và password để trả lời lời nhắc đăng nhập, và Log Command (ví dụ `logread -f`). Tab SHALL luôn hiện lời cảnh báo Telnet gửi password và mọi dòng không mã hoá. Password SHALL được lưu như password của Device SSH.

#### Scenario: Không có Log Command
- **WHEN** "router-old" không có Log Command và người dùng bấm ▶
- **THEN** hệ thống hỏi lệnh cần chạy trước khi theo dõi

### Requirement: Test theo Connection Type
Nút Test trong tab Device SHALL thử đúng kiểu đang chọn và SHALL báo kết quả bằng một câu: SSH đăng nhập và liệt kê thư mục; ADB tìm thấy máy và Logcat trả lời; Serial mở cổng và đọc vài dòng; Telnet đăng nhập và chạy Log Command. Test SHALL NOT tạo Live Log Space.

#### Scenario: Test Serial
- **WHEN** người dùng bấm Test ở "board-01"
- **THEN** hệ thống báo "Opened /dev/tty.usbserial-1410 at 115200 and read 12 lines in 3 s." và không có Live Log Space mới
