## MODIFIED Requirements

### Requirement: Danh sách Devices phẳng
Dock Devices SHALL liệt kê dòng This Computer ở đầu (spec `this-computer`), rồi mọi Device đã lưu thành một danh sách phẳng xếp theo tên, mỗi Device một dòng với icon theo Connection Type, chấm trạng thái, tên và địa chỉ ngắn của nó; trạng thái kết nối đầy đủ (connected, connecting, connection lost, lỗi của lần thử gần nhất) SHALL nằm ở tooltip của dòng. Danh sách SHALL NOT có Device Group, thư mục hay dòng lồng bên dưới một Device (kể cả các Log Space đang đọc Device đó). Trên danh sách SHALL có ô lọc theo tên, địa chỉ, Connection Type hoặc tag; không khớp Device nào thì SHALL ghi "No Device matches" kèm chữ đã gõ. Settings của Device SHALL có Tags và SHALL NOT có ô chọn group.

#### Scenario: Mở dock Devices
- **WHEN** người dùng có 12 Device, trong đó 4 Device mang tag "prod"
- **THEN** dock hiện dòng This Computer rồi 12 dòng ngang hàng theo tên, không có dòng nhóm "prod" nào

#### Scenario: Lọc theo tag và kiểu
- **WHEN** người dùng gõ "lab adb" vào ô lọc
- **THEN** chỉ còn "pixel-7" và "tv-box"

### Requirement: Dock Devices khi chưa có Device
Khi chưa có Device nào được lưu, dock Devices SHALL hiện dòng This Computer, rồi bên dưới ghi "No Devices yet" kèm một câu nói Device là gì (SSH, ADB, Serial hoặc Telnet) và nút Add Device…. Nếu `~/.ssh/config` có host chưa lưu, gợi ý Import SHALL hiện ngay bên dưới; import xong thì danh sách Device thay cho dòng trống.

#### Scenario: Import từ trang mở đầu
- **WHEN** người dùng bấm "Import 5 hosts from ~/.ssh/config" trên trang mở đầu
- **THEN** dock Devices mở với dòng This Computer và 5 Device vừa import, và trang mở đầu vẫn còn vì chưa có Log Space nào

#### Scenario: Chưa lưu Device nào
- **WHEN** người dùng mới cài app và mở dock Devices
- **THEN** dock có dòng This Computer, rồi "No Devices yet" và nút Add Device…
