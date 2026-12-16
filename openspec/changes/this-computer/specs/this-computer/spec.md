## ADDED Requirements

### Requirement: Dòng This Computer trong dock Devices
Dock Devices SHALL có một dòng This Computer, tên theo hệ điều hành ("This Mac" trên macOS, "This PC" trên Windows, "This Computer" trên Linux), luôn ở đầu danh sách, trước mọi Device đã lưu, với icon máy tính và không có chấm trạng thái. Dòng này SHALL có mặt cả khi ô lọc khớp tên của nó hoặc khi ô lọc trống, và SHALL bị ẩn khi ô lọc không khớp tên của nó. This Computer SHALL NOT có Device Settings, tab Device, Device Files trong app, Device Shell, Device Variables hay Terminal. App SHALL NOT chạy lệnh nào trên máy này để đọc log.

#### Scenario: Mở dock Devices
- **WHEN** người dùng trên macOS có 3 Device đã lưu và mở dock Devices
- **THEN** dòng đầu là "This Mac", rồi tới 3 Device theo tên

#### Scenario: Lọc
- **WHEN** người dùng gõ "prod" vào ô lọc
- **THEN** dòng "This Mac" bị ẩn, chỉ còn các Device khớp "prod"

### Requirement: Bấm This Computer mở bộ chọn để Follow
Bấm một lần hoặc double click lên This Computer SHALL mở bộ chọn Open ở phần máy này với công tắc Open/Follow ở Follow, và SHALL NOT mở tab nào. Tooltip của dòng SHALL ghi thao tác này.

#### Scenario: Double click
- **WHEN** người dùng double click "This Mac" trong dock Devices
- **THEN** bộ chọn Open mở ở phần "This Mac", công tắc ở Follow, và không có tab Device nào mở

### Requirement: Menu chuột phải của This Computer
Chuột phải lên This Computer SHALL mở menu gồm đúng một mục "Follow output of a program…". Menu SHALL NOT có Duplicate, Copy address hay Delete Device….

#### Scenario: Mở menu
- **WHEN** người dùng chuột phải "This Mac"
- **THEN** menu chỉ có "Follow output of a program…"

### Requirement: Hộp Open của hệ điều hành theo công tắc Follow
Mục "Browse this Mac…" (hoặc "Browse this PC…") trong bộ chọn SHALL mở hộp Open của hệ điều hành. Khi công tắc Open/Follow ở Follow, các file được chọn SHALL được Follow như Local Live File vào Live Log Space đang chọn làm đích, hoặc vào một Live Log Space mới khi không có đích; khi ở Open, chúng SHALL được mở thành Static Log Space như trước.

#### Scenario: Follow bằng hộp Open
- **WHEN** công tắc ở Follow, người dùng bấm "Browse this Mac…" và chọn `~/app/flutter.log`
- **THEN** `flutter.log` được Follow trong một Live Log Space và nhận dòng mới khi file được ghi thêm

#### Scenario: Open như cũ
- **WHEN** công tắc ở Open, người dùng bấm "Browse this Mac…" và chọn `~/app/old.log`
- **THEN** `old.log` mở thành một Static Log Space

### Requirement: Follow output of a program
Mục "Follow output of a program…" SHALL có ở phần máy này của bộ chọn và trong menu chuột phải của This Computer. Nó SHALL mở một hộp có: ô đường dẫn file log (mặc định `<thư mục Project>/logs/program.log`, hoặc `~/logs/program.log` khi không có Project), một lệnh mẫu theo hệ điều hành ghi output của chương trình vào file đó với nút Copy, và nút Follow. Lệnh mẫu SHALL gồm cả stdout và stderr, SHALL vẫn in output ra terminal của người dùng, và trên Windows SHALL ghi file bằng UTF-8. Follow SHALL theo dõi file đó như Local Live File kể cả khi file chưa có; khi file chưa có, tab SHALL ghi "Waiting for <đường dẫn>" và dòng SHALL hiện khi file xuất hiện. App SHALL NOT chạy lệnh mẫu.

#### Scenario: Lệnh mẫu trên macOS
- **WHEN** người dùng mở "Follow output of a program…" trên macOS với đường dẫn `~/app/logs/flutter.log`
- **THEN** hộp hiện lệnh `<your command> 2>&1 | tee -a ~/app/logs/flutter.log` và nút Copy

#### Scenario: Follow trước khi chạy chương trình
- **WHEN** `~/app/logs/flutter.log` chưa có, người dùng bấm Follow, rồi chạy `flutter run 2>&1 | tee -a ~/app/logs/flutter.log` trong terminal của họ
- **THEN** tab ghi "Waiting for ~/app/logs/flutter.log" tới khi file xuất hiện, rồi hiện các dòng của `flutter run` khi chúng được ghi

#### Scenario: Chạy lại chương trình
- **WHEN** người dùng dừng `flutter run` rồi chạy lại với `tee` không có `-a`, làm file bị ghi lại từ đầu
- **THEN** view có Break "truncated" rồi các dòng của lần chạy mới

### Requirement: File UTF-16 và BOM UTF-8
Khi một file local bắt đầu bằng BOM UTF-16 (`FF FE` hoặc `FE FF`), hệ thống SHALL NOT hiện nội dung đã giải mã sai; file SHALL hiện thông báo "This file is UTF-16" kèm cách ghi lại file bằng UTF-8, và SHALL NOT có dòng nào trong view. Khi một file bắt đầu bằng BOM UTF-8 (`EF BB BF`), BOM SHALL NOT xuất hiện trong text của dòng đầu.

#### Scenario: File của PowerShell 5.1
- **WHEN** người dùng Follow `app.log` do `prog > app.log` trong Windows PowerShell 5.1 ghi ra
- **THEN** `app.log` hiện "This file is UTF-16" kèm cách ghi bằng UTF-8, và không có dòng ký tự rác nào

#### Scenario: BOM UTF-8
- **WHEN** `app.log` bắt đầu bằng BOM UTF-8 rồi tới `10:00:01 INFO start`
- **THEN** dòng đầu là `10:00:01 INFO start`, không có ký tự lạ ở đầu
