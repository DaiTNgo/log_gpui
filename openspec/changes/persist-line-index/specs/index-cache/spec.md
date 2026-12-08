## ADDED Requirements

### Requirement: Lưu kết quả Indexing xuống đĩa
Khi Indexing của một file local hay Archive Entry xong, và Indexing mất từ 1 s trở lên hoặc file từ 64 MB trở lên, hệ thống SHALL ghi kết quả Indexing của file vào Index Cache trong `<app data>/index-cache/`, ở nền. Hệ thống SHALL NOT ghi khi Indexing bị huỷ hoặc lỗi. Ghi lỗi SHALL NOT ảnh hưởng tới view và SHALL NOT để lại file dở.

#### Scenario: File lớn được lưu
- **WHEN** người dùng mở một file 376 MB, Indexing xong
- **THEN** Index Cache của file được ghi, và view không bị chặn trong lúc ghi

#### Scenario: File nhỏ không được lưu
- **WHEN** người dùng mở một file 2 MB, Indexing xong trong 30 ms
- **THEN** không có Index Cache nào được ghi cho file đó

#### Scenario: Đĩa đầy
- **WHEN** ghi Index Cache thất bại vì đĩa đầy
- **THEN** view vẫn đầy đủ như khi không có cache, và trong `index-cache/` không còn file ghi dở

### Requirement: Mở file không đổi từ Index Cache
Khi mở một file có Index Cache, nếu file trên đĩa giống hệt lúc ghi cache (cùng định danh, độ dài, hash 4 KiB đầu và cuối), và Log Format cùng các Detected Fields đang bật giống lúc ghi, hệ thống SHALL dựng view từ cache mà không đọc lại text của file. View SHALL có đủ Filter Values, số đếm, Coverage và Time Histogram như sau khi Indexing xong.

#### Scenario: Mở lại Project
- **WHEN** người dùng đóng app khi có tab mở file 376 MB, 3.000.000 dòng, rồi mở lại app
- **THEN** tab hiện đủ 3.000.000 dòng và Filter Values có số đếm trong vòng 200 ms, không hiện tiến độ Indexing

#### Scenario: Chọn lại Dormant Tab
- **WHEN** một tab đã thành Dormant và file của nó không đổi, rồi người dùng chọn lại tab
- **THEN** view được dựng từ Index Cache, không index lại

### Requirement: File chỉ được ghi thêm thì chỉ index phần mới
Khi file trên đĩa dài hơn lúc ghi cache và phần đã index không đổi, hệ thống SHALL dựng view từ cache rồi SHALL chỉ index phần được ghi thêm, có tiến độ.

#### Scenario: Log được ghi thêm khi app đóng
- **WHEN** app đóng lúc file có 3.000.000 dòng, file được ghi thêm 10.000 dòng, rồi app mở lại
- **THEN** view hiện ngay 3.000.000 dòng từ cache, rồi thêm 10.000 dòng mới, và chỉ phần mới được đọc từ đĩa

### Requirement: Cache không khớp thì index lại
Hệ thống SHALL bỏ Index Cache và index lại từ đầu, như khi không có cache, khi một trong các điều sau đúng:
- file bị thay, cắt ngắn, hoặc hash 4 KiB đầu hay cuối khác lúc ghi;
- Log Format hoặc các Detected Fields đang bật khác lúc ghi;
- cache được ghi bởi phiên bản app có cách index khác;
- cache hỏng hoặc thiếu phần.

Hệ thống SHALL NOT hiện một view dựng từ cache không khớp.

#### Scenario: File bị rotate
- **WHEN** `app.log` có Index Cache, rồi bị đổi tên thành `app.log.1` và một `app.log` mới được tạo, rồi người dùng mở lại Project
- **THEN** `app.log` mới được index từ đầu, và cache cũ bị xoá

#### Scenario: Đổi Log Format
- **WHEN** người dùng đổi Log Format của một file có Index Cache
- **THEN** file được index lại với Log Format mới, như trước change

#### Scenario: Cache hỏng
- **WHEN** `index.bin` của một file bị cắt ngắn hoặc sai CRC
- **THEN** file được index lại từ đầu, view đúng, và người dùng không thấy lỗi

### Requirement: Kết quả dựng từ cache giống hệt index lại
Mọi thứ người dùng thấy trên một view dựng từ Index Cache SHALL giống hệt view index lại trên cùng file: các dòng và số dòng, level, timestamp và Continuation Line, Filter Values và số đếm, Coverage, độ rộng cột, Search Matches, Time Histogram, Go To Time và Marker.

#### Scenario: So sánh hai đường
- **WHEN** cùng một file được mở một lần từ Index Cache và một lần index lại, với cùng Log Format, Filter và Search
- **THEN** danh sách dòng, Filter Values, số đếm, số Matches và các cột của Time Histogram giống hệt nhau

### Requirement: Dọn Index Cache
Hệ thống SHALL xoá Index Cache của một file khi file rời Log Space, hoặc khi Log Space chứa nó bị xoá. Lúc khởi động, hệ thống SHALL xoá cache không có Log Space nào trỏ tới, và cache không được mở quá 14 ngày. Tổng dung lượng của `index-cache/` SHALL NOT vượt giới hạn trong Settings (mặc định 1 GB); khi vượt, hệ thống SHALL bỏ cache lâu nhất chưa được mở, trừ cache của file thuộc tab đang mở. Xoá thư mục `index-cache/` SHALL luôn an toàn: file được index lại.

#### Scenario: Xoá Log Space
- **WHEN** người dùng xoá một Log Space có file đã có Index Cache
- **THEN** Index Cache của các file đó bị xoá

#### Scenario: Vượt giới hạn dung lượng
- **WHEN** giới hạn là 1 GB, `index-cache/` đang dùng 950 MB, và một file mới cần 120 MB cache
- **THEN** cache lâu nhất chưa được mở bị bỏ cho tới khi tổng dưới 1 GB, và cache của file thuộc tab đang mở được giữ

### Requirement: Bật tắt Index Cache trong Settings
Settings SHALL có công tắc Index Cache (mặc định bật) và giới hạn dung lượng. Khi tắt, hệ thống SHALL xoá `index-cache/`, SHALL NOT ghi hay đọc cache, và mọi file được index như trước change.

#### Scenario: Tắt Index Cache
- **WHEN** người dùng tắt Index Cache trong Settings rồi mở lại Project
- **THEN** thư mục `index-cache/` không còn, và mọi file được index từ đầu
