# archive-unpack Specification

## Purpose
Mở một Archive trên máy này thì giải nén nó ra cạnh chính nó thành file thường (Unpacked File): đặt tên, không ghi đè, dùng lại, tên entry an toàn, dung lượng đĩa và thông báo.

## Requirements
### Requirement: Giải nén ra cạnh Archive
Khi người dùng mở một Archive trên máy này (Open Files, kéo thả, Open Folder, Recent, dòng lệnh), hệ thống SHALL giải nén nó vào chính folder chứa Archive. Archive nhiều file (`.zip`, `.tar`, `.tar.gz`/`.tgz`) SHALL ra một folder mang tên Archive bỏ đuôi (`foo.zip` thành `foo/`, `logs.tar.gz` thành `logs/`), giữ nguyên tên và cây thư mục bên trong. File nén đơn (`.gz`, `.zst`, `.xz`, `.bz2`) SHALL ra một file cạnh nó, mang tên bỏ đuôi nén (`app.log.1.gz` thành `app.log.1`). Các file ra là Unpacked File và SHALL được mở như file local. `__MACOSX/` và `.DS_Store` SHALL NOT được giải nén.

#### Scenario: Zip ra folder cạnh nó
- **WHEN** người dùng mở `~/Downloads/bundle.zip` chứa `var/log/app.log` và `var/log/sys.log`
- **THEN** `~/Downloads/bundle/var/log/app.log` và `~/Downloads/bundle/var/log/sys.log` có trên đĩa, và Static Log Space "bundle" đọc hai file đó

#### Scenario: File nén đơn ra file cạnh nó
- **WHEN** người dùng mở `~/logs/app.log.1.gz`
- **THEN** `~/logs/app.log.1` có trên đĩa với nội dung đã giải nén, và Log Space đọc file đó

#### Scenario: Rác của macOS
- **WHEN** người dùng mở `bundle.zip` có `__MACOSX/._app.log` và `.DS_Store`
- **THEN** cả hai không có trong `bundle/`

### Requirement: Không ghi đè
Hệ thống SHALL NOT ghi đè một file hay folder đã có. Khi tên đích đã có mà không phải Unpacked File của chính Archive đó, hệ thống SHALL dùng tên đầu tiên còn trống bằng cách thêm ` (2)`, ` (3)`… trước đuôi (`foo (2)/`, `app (2).log`).

#### Scenario: Folder trùng tên của người dùng
- **WHEN** `~/Downloads/bundle/` đã có sẵn từ trước, không do app giải nén, và người dùng mở `~/Downloads/bundle.zip`
- **THEN** các file ra trong `~/Downloads/bundle (2)/`, và không file nào trong `~/Downloads/bundle/` bị đổi

#### Scenario: File nén đơn trùng tên
- **WHEN** `~/logs/app.log.1` đã có sẵn từ trước và người dùng mở `~/logs/app.log.1.gz`
- **THEN** file ra là `~/logs/app.log (2).1`, và `~/logs/app.log.1` không đổi

### Requirement: Dùng lại Unpacked File
Hệ thống SHALL nhớ mỗi Unpacked File ra từ Archive nào (đường dẫn, kích thước và thời điểm sửa của Archive). Khi mở lại đúng Archive đó và nó chưa đổi, hệ thống SHALL dùng các Unpacked File còn trên đĩa thay vì giải nén lại, và chỉ giải nén những entry cần mà chưa có. Archive đã đổi (khác kích thước hoặc thời điểm sửa) SHALL được giải nén như một Archive mới, theo luật không ghi đè. Sổ ghi này SHALL nằm trong folder dữ liệu của app, SHALL NOT là file ẩn cạnh Archive.

#### Scenario: Mở lại từ Recent
- **WHEN** người dùng đã mở `bundle.zip` một lần, rồi mở lại nó từ Recent
- **THEN** Log Space đọc các file trong `bundle/` có sẵn, không có tiến độ giải nén, và không có `bundle (2)/`

#### Scenario: Người dùng đã xoá một Unpacked File
- **WHEN** người dùng đã xoá `bundle/var/log/sys.log`, rồi mở lại `bundle.zip` chưa đổi
- **THEN** chỉ `sys.log` được giải nén lại vào `bundle/var/log/`, và `app.log` không bị ghi lại

#### Scenario: Archive đã đổi
- **WHEN** `bundle.zip` được thay bằng một bản mới khác kích thước, và người dùng mở nó
- **THEN** các file ra trong `bundle (2)/`, và `bundle/` không đổi

### Requirement: Chỉ entry được chọn
Khi người dùng bỏ tick một số entry của Archive trong Open picker, hệ thống SHALL chỉ giải nén các entry còn được tick, vào đúng chỗ của chúng trong folder của Archive. Lần mở sau tick thêm entry SHALL giải nén thêm vào cùng folder đó nếu Archive chưa đổi.

#### Scenario: Tick một entry của zip lớn
- **WHEN** `big.zip` có 200 entry, người dùng chỉ để tick `logs/app.log` trong Open picker và mở
- **THEN** chỉ `big/logs/app.log` có trên đĩa

#### Scenario: Tick thêm lần sau
- **WHEN** sau đó người dùng mở lại `big.zip` chưa đổi và tick thêm `logs/sys.log`
- **THEN** `big/logs/sys.log` được thêm vào `big/`, không có `big (2)/`

### Requirement: Archive lồng nhau
Một Archive nằm bên trong Archive khác SHALL được giải nén ra như một file, SHALL NOT được giải nén tiếp hay mở trong Log Space. Người dùng tự mở nó thì nó SHALL được giải nén ra cạnh chính nó.

#### Scenario: Zip chứa tar.gz
- **WHEN** người dùng mở `bundle.zip` chứa `day1.tar.gz` và `app.log`
- **THEN** `bundle/day1.tar.gz` có trên đĩa nhưng không có `bundle/day1/`, và Log Space chỉ có `app.log`

### Requirement: Tên entry an toàn
Hệ thống SHALL NOT ghi ra ngoài folder đích. Trong tên entry, các phần `..`, `.` và phần gốc của đường dẫn tuyệt đối (`/`, `C:\`) SHALL bị bỏ. Trên Windows, ký tự `< > : " | ? *` và ký tự điều khiển SHALL được thay bằng `_`, và tên dành riêng (`CON`, `PRN`, `AUX`, `NUL`, `COM1`…`COM9`, `LPT1`…`LPT9`) SHALL được thêm `_`. Entry có đường dẫn vẫn quá dài với hệ thống file SHALL bị bỏ qua; các entry khác SHALL vẫn được giải nén và mở, và thông báo SHALL nêu tên các entry bị bỏ qua.

#### Scenario: Zip-slip
- **WHEN** `evil.zip` có entry `../../.ssh/authorized_keys`
- **THEN** file ra là `evil/.ssh/authorized_keys`, và không có gì được ghi ngoài `evil/`

#### Scenario: Ký tự cấm trên Windows
- **WHEN** trên Windows người dùng mở `bundle.zip` có entry `logs/12:00.log` và `logs/CON.log`
- **THEN** các file ra là `bundle\logs\12_00.log` và `bundle\logs\CON_.log`

#### Scenario: Đường dẫn quá dài
- **WHEN** một entry của `bundle.zip` có đường dẫn vượt giới hạn của hệ thống file, các entry khác bình thường
- **THEN** các entry khác được mở, và thông báo nêu tên entry bị bỏ qua

### Requirement: Folder không ghi được
Khi folder chứa Archive không ghi được (chỉ đọc, ổ mạng chỉ đọc, disk image, không có quyền), hệ thống SHALL giải nén vào folder `Extracted/` trong folder dữ liệu của app, theo cùng luật tên, không ghi đè và dùng lại, và SHALL thông báo đường dẫn đó cùng lý do.

#### Scenario: Zip trên disk image
- **WHEN** người dùng mở `/Volumes/Logs/bundle.zip` trên một disk image chỉ đọc
- **THEN** các file ra trong `<folder dữ liệu của app>/Extracted/bundle/`, và thông báo nói folder của Archive không ghi được và nêu chỗ đã giải nén

### Requirement: Dung lượng đĩa
Trước khi ghi, hệ thống SHALL kiểm tra các entry có kích thước biết trước có vừa chỗ trống của đĩa đích hay không, chừa lại 512 MB. Entry chưa biết kích thước SHALL được kiểm tra trong lúc ghi và dừng khi chỗ trống xuống dưới mức đó, không để lại file dở. Mỗi entry SHALL tối đa 8 GB. Khi không đủ chỗ, hệ thống SHALL từ chối kèm dung lượng cần và dung lượng còn trống, và SHALL NOT chuyển sang folder `Extracted/`.

#### Scenario: Đĩa không đủ chỗ
- **WHEN** `big.zip` trên ổ USB cần 6 GB và ổ đó chỉ còn 4 GB trống
- **THEN** không file nào được ghi, Log Space không được tạo, và thông báo nêu 6 GB cần và 4 GB trống

### Requirement: Tiến độ và nơi giải nén
Trong lúc giải nén, status bar SHALL hiện "Unpacking <tên Archive>…" kèm tiến độ. Khi xong, status bar SHALL hiện "Unpacked to <folder>" kèm nút Show in Finder (Show in Explorer trên Windows, Show in Folder trên Linux) mở folder đó. Khi Unpacked File đã có sẵn và không giải nén gì, thông báo này SHALL NOT hiện.

#### Scenario: Giải nén xong
- **WHEN** người dùng mở `~/Downloads/bundle.zip` lần đầu và giải nén xong
- **THEN** status bar hiện "Unpacked to ~/Downloads/bundle" kèm Show in Finder, và bấm nút đó mở `~/Downloads/bundle/` trong Finder

### Requirement: Archive mở cùng Unpacked File của nó
Khi trong một lần mở có cả một Archive và các Unpacked File của chính Archive đó, mỗi file SHALL chỉ có một lần trong Log Space. Thêm Archive vào Log Space đã có Unpacked File của nó SHALL bỏ qua các file đã có, kèm thông báo file đã có như khi thêm file trùng.

#### Scenario: Open Folder có cả file nén và file đã giải nén
- **WHEN** `~/logs/` có `app.log`, `app.log.1.gz` và `app.log.1` do app đã giải nén từ `app.log.1.gz`, và người dùng Open Folder `~/logs/`
- **THEN** Log Space có `app.log` và `app.log.1`, mỗi file một lần, và không có `app.log (2).1`

### Requirement: File nén từ Device không phải Archive
File nén tải từ một Device (Rotated File khi Load more, Remote Copy) SHALL NOT theo luật giải nén ra cạnh Archive; chúng SHALL vẫn nằm trong folder Device copies của app như trước.

#### Scenario: Load more vào Rotated File
- **WHEN** Load more trên một Live Log Space đọc tới `web1:/var/log/app.log.2.gz`
- **THEN** không có file nào được ghi vào folder của người dùng
