## ADDED Requirements

### Requirement: Máy này không có dòng trong dock Devices
Dock Devices SHALL NOT có dòng cho máy này. Log trên máy này SHALL được mở bằng Open Files (bộ chọn Open, ⌘O), ở phần "This Mac" (hoặc "This PC", "This Computer" theo hệ điều hành) của nó, nơi có công tắc Open/Follow. App SHALL NOT chạy lệnh nào trên máy này để đọc log.

#### Scenario: Dock Devices
- **WHEN** người dùng mở dock Devices
- **THEN** dock chỉ có các Device đã lưu, không có dòng nào cho máy này

#### Scenario: Follow file trên máy này
- **WHEN** người dùng mở Open Files và đặt công tắc ở Follow
- **THEN** phần "This Mac" của bộ chọn Follow các file đã chọn như Local Live File

### Requirement: Hộp Open của hệ điều hành theo công tắc Follow
Mục "Browse this Mac…" (hoặc "Browse this PC…") trong bộ chọn SHALL mở hộp Open của hệ điều hành. Khi công tắc Open/Follow ở Follow, các file được chọn SHALL được Follow như Local Live File vào Live Log Space đang chọn làm đích, hoặc vào một Live Log Space mới khi không có đích; khi ở Open, chúng SHALL được mở thành Static Log Space như trước.

#### Scenario: Follow bằng hộp Open
- **WHEN** công tắc ở Follow, người dùng bấm "Browse this Mac…" và chọn `~/app/flutter.log`
- **THEN** `flutter.log` được Follow trong một Live Log Space và nhận dòng mới khi file được ghi thêm

#### Scenario: Open như cũ
- **WHEN** công tắc ở Open, người dùng bấm "Browse this Mac…" và chọn `~/app/old.log`
- **THEN** `old.log` mở thành một Static Log Space

### Requirement: Follow file local chờ file chưa có
Nguồn của một Local Live File SHALL chờ khi file chưa có: tab SHALL ghi "Waiting for <đường dẫn>" và dòng SHALL hiện khi file xuất hiện; khi file bị ghi lại từ đầu, view SHALL có Break "truncated". Khi công tắc ở Follow, bộ chọn SHALL nhận một đường dẫn tuyệt đối chưa có nếu thư mục chứa nó đã có (không nhận khi thư mục không có, khi đường dẫn kết thúc bằng `/`, hoặc có glob). Bộ chọn SHALL NOT có mục riêng cho "Follow output of a program…" (bỏ 2026-12-19: Terminal… đã chạy chương trình và lấy output làm log). App SHALL NOT chạy lệnh nào trên máy này ngoài những gì người dùng gõ vào Log Terminal.

#### Scenario: File biến mất rồi xuất hiện lại
- **WHEN** một Local Live File đang Follow bị xoá, rồi được tạo lại
- **THEN** tab ghi "Waiting for <đường dẫn>" tới khi file xuất hiện, rồi hiện các dòng khi chúng được ghi

#### Scenario: Follow file chưa có
- **WHEN** `~/app/logs/late.log` chưa có nhưng `~/app/logs/` có, công tắc ở Follow, người dùng gõ đường dẫn đó và bấm Open
- **THEN** một Live Log Space mở, tab ghi "Waiting for ~/app/logs/late.log", và các dòng hiện khi file được tạo

#### Scenario: Thư mục không có
- **WHEN** người dùng gõ `~/app/nope/x.log` mà `~/app/nope/` không có, công tắc ở Follow, rồi bấm Open
- **THEN** bộ chọn vẫn mở và không Follow gì

#### Scenario: Chạy lại chương trình
- **WHEN** chương trình ghi file bị dừng rồi chạy lại làm file bị ghi lại từ đầu
- **THEN** view có Break "truncated" rồi các dòng của lần chạy mới

#### Scenario: Không có mục riêng cho chương trình
- **WHEN** người dùng mở phần "This Mac" của bộ chọn Open
- **THEN** phần đó có Terminal…, Follow a browser… và "Browse this Mac…", không có dòng `~/` và không có "Follow output of a program…"

### Requirement: File UTF-16 và BOM UTF-8
Khi một file local bắt đầu bằng BOM UTF-16 (`FF FE` hoặc `FE FF`), hệ thống SHALL NOT hiện nội dung đã giải mã sai; file SHALL hiện thông báo "This file is UTF-16" kèm cách ghi lại file bằng UTF-8, và SHALL NOT có dòng nào trong view. Khi một file bắt đầu bằng BOM UTF-8 (`EF BB BF`), BOM SHALL NOT xuất hiện trong text của dòng đầu.

#### Scenario: File của PowerShell 5.1
- **WHEN** người dùng Follow `app.log` do `prog > app.log` trong Windows PowerShell 5.1 ghi ra
- **THEN** `app.log` hiện "This file is UTF-16" kèm cách ghi bằng UTF-8, và không có dòng ký tự rác nào

#### Scenario: BOM UTF-8
- **WHEN** `app.log` bắt đầu bằng BOM UTF-8 rồi tới `10:00:01 INFO start`
- **THEN** dòng đầu là `10:00:01 INFO start`, không có ký tự lạ ở đầu

### Requirement: Follow a browser
Mục "Follow a browser…" SHALL có ở phần máy này của bộ chọn Open. Nó SHALL mở một hộp có: ô URL (ví dụ `localhost:3000`), ô URL Pattern được điền sẵn từ URL theo host và cổng với mọi đường dẫn (`localhost:3000/*`) và sửa được, ô đích Live Log Space, và nút Follow. Nút Follow SHALL bị tắt khi ô URL trống. Bấm Follow SHALL, theo thứ tự:

1. Dùng Device Browser đã lưu đầu tiên (theo tên) có host `127.0.0.1` (hoặc trống) và cổng 9222. Khi không có, app SHALL tạo và lưu một Device Browser tên "Browser on This Mac" ("Browser on This PC", "Browser on This Computer"), host `127.0.0.1`, cổng 9222. Device này là một Device Browser bình thường: có Settings, Connect, quyền agent như mọi Device.
2. Khi không có trình duyệt nào ở cổng đó, mở trình duyệt như nút "Open a browser" của Device đó (cùng profile riêng), với URL đã gõ. Khi một trình duyệt Chromium đã trả lời ở cổng đó, dùng lại nó và mở URL trong một tab mới, trừ khi đã có tab khớp URL Pattern.
3. Thêm URL Pattern vào Live Log Space đích: một Live Log Space mới đặt tên theo host và cổng của URL, hoặc một Live Log Space được chọn trong ô đích. Ô đích SHALL chỉ liệt kê các Live Log Space mà nguồn Browser Console của Device đó được thêm vào theo luật đang có hiệu lực.

Khi một chương trình không phải Chromium trả lời ở cổng đó, hộp SHALL báo như "Open a browser" và SHALL NOT thêm URL Pattern. Khi không tìm thấy Chrome hay Edge, hộp SHALL báo cách đặt đường dẫn trình duyệt trong Settings của Device. App SHALL NOT chạy JavaScript trong tab nào.

#### Scenario: Lần đầu
- **WHEN** không có Device Browser nào, không có trình duyệt nào ở cổng 9222, người dùng mở "Follow a browser…" trên macOS, gõ `localhost:3000` và bấm Follow
- **THEN** Device "Browser on This Mac" (`127.0.0.1:9222`) được tạo, Chrome mở với profile riêng của app ở `http://localhost:3000`, và một Live Log Space mới "localhost:3000" theo URL Pattern `localhost:3000/*`

#### Scenario: Trình duyệt đã mở
- **WHEN** Chrome do app mở đang chạy ở cổng 9222 với tab `http://localhost:3000/cart`, và người dùng làm "Follow a browser…" với `localhost:3000`
- **THEN** app không mở tab mới, và tab `localhost:3000/cart` thành một nguồn của Live Log Space đích

#### Scenario: Reload và tab mới
- **WHEN** Live Log Space đang theo URL Pattern `localhost:3000/*`, và người dùng reload trang rồi mở thêm tab `http://localhost:3000/checkout`
- **THEN** các dòng console sau reload và của tab mới đều vào Log Space đó mà người dùng không phải làm gì thêm

#### Scenario: Sửa URL Pattern
- **WHEN** người dùng gõ URL `localhost:3000/admin` rồi sửa URL Pattern thành `localhost:3000/admin/*`
- **THEN** chỉ các tab có URL khớp `localhost:3000/admin/*` được đọc
