# device-files-browse Specification

## Purpose
Cách Device Files duyệt thư mục của một Device SSH: sắp xếp, lọc, đường dẫn và breadcrumb, Back/Forward, chọn bằng click và bàn phím, menu, sửa tên trên dòng, dialog nổi, Follow, liên kết với Shell, và không làm danh sách dịch chuyển.
## Requirements
### Requirement: Sắp xếp theo cột
Header của danh sách Device Files SHALL có Name, Size và Modified bấm được. Bấm lần đầu SHALL sắp Name tăng dần, còn Size và Modified giảm dần (lớn nhất, mới nhất trước), và bấm lần nữa SHALL đảo chiều. Cột đang dùng SHALL có mũi tên chỉ chiều. Thư mục SHALL luôn đứng trước file. Khi sắp theo Size, các thư mục SHALL được xếp với nhau theo tên. Cách sắp xếp SHALL được nhớ qua các lần mở app và dùng chung cho mọi Device.

#### Scenario: Sắp theo giờ sửa mới nhất
- **WHEN** người dùng ở `/var/log/api/` bấm Modified một lần
- **THEN** các thư mục vẫn đứng đầu, rồi đến file sửa gần nhất, và Modified có mũi tên ↓

#### Scenario: Nhớ cách sắp xếp
- **WHEN** người dùng sắp theo Size, đóng app rồi mở lại tab của Device
- **THEN** danh sách vẫn sắp theo Size

### Requirement: Lọc nhanh
Device Files SHALL có ô Filter, mở bằng icon kính lúp ở cuối dòng đường dẫn hoặc ⌘F khi danh sách có focus. Ô Filter SHALL mở ngay trong dòng đường dẫn, thế chỗ icon kính lúp, để danh sách SHALL NOT dịch chuyển khi Filter mở hay đóng. Dòng ngay dưới đường dẫn SHALL có chiều cao cố định, và các trạng thái "Deleting… N/M" (có Stop) và "Waiting for *.log in …" (có Cancel) SHALL hiện trong dòng đó thay vì chèn thêm dòng phía trên danh sách. Ô này SHALL chỉ hiện những dòng có tên chứa chuỗi đã gõ, không phân biệt hoa thường. Filter SHALL NOT chọn dòng nào và SHALL NOT đổi ô đường dẫn. Esc trong ô Filter SHALL xoá nó, và chuyển sang thư mục khác SHALL xoá Filter. Khi không còn dòng nào khớp, danh sách SHALL ghi "No names contain “<chuỗi>”".

#### Scenario: Lọc trong thư mục log
- **WHEN** người dùng gõ `worker` vào Filter ở `/var/log/api/`
- **THEN** chỉ còn `worker.log` và `worker.log.1`, và không dòng nào được chọn

### Requirement: Nút Home
Thanh công cụ của Device Files SHALL có nút icon Home. Bấm Home SHALL chuyển tới thư mục home của Device, tức Home trong Device Settings hoặc `~` của user.

#### Scenario: Về home
- **WHEN** người dùng đang ở `/var/log/api/` và bấm Home
- **THEN** Files liệt kê `/home/deploy/`

### Requirement: Cột Permissions và Owner
Menu cột ở header SHALL cho bật hoặc tắt hai cột Permissions (dạng `drwxr-x---`) và Owner (dạng `deploy:adm`). Cả hai SHALL ẩn mặc định, và lựa chọn SHALL được nhớ. Khi server chỉ gửi uid và gid, cột Owner SHALL hiện số.

#### Scenario: Bật cột Permissions
- **WHEN** người dùng bật Permissions ở menu cột
- **THEN** mỗi dòng có thêm quyền, ví dụ `-rw-r-----` cho `app.log`, và tên dài bị cắt bằng `…` thay vì đè lên cột khác

### Requirement: Symlink
Một symlink SHALL hiện như thứ nó trỏ tới (thư mục mở được, file Follow được), với icon có mũi tên nhỏ, và tooltip SHALL ghi "→ <đích>". Link hỏng SHALL hiện mờ, và tooltip SHALL ghi "Broken link → <đích>".

#### Scenario: Link tới file log hiện hành
- **WHEN** `/var/log/api/current.log` là symlink tới `app-2026-12-17.log`
- **THEN** `current.log` có icon link, Follow được, và tooltip ghi "→ app-2026-12-17.log"

### Requirement: Chọn và mở
Dòng của Device Files SHALL NOT có checkbox. Click vào một dòng, file hay thư mục, SHALL chỉ chọn riêng dòng đó, không mở và không đọc gì. Cmd-click (Ctrl-click trên Windows) SHALL thêm hoặc bỏ một dòng khỏi selection. Shift-click SHALL chọn mọi dòng từ dòng neo tới dòng này. Double-click vào thư mục SHALL mở thư mục; double-click vào file của Device SSH SHALL là Edit (xem spec `device-files-edit`); với file nén, hoặc Device không phải SSH, SHALL Open a copy riêng file đó (Remote Copy vào Static Log Space) để xem. Follow SHALL đi qua nút Follow ở thanh dưới hoặc menu, không qua double-click. Chuột phải hoặc ⋯ trên một dòng nằm trong selection SHALL mở menu cho cả selection; trên một dòng nằm ngoài, SHALL chọn riêng dòng đó rồi mở menu. Menu từ chuột phải SHALL hiện tại con trỏ; menu từ ⋯ SHALL hiện dưới nút. Mục mặc định (lệnh của double-click) SHALL đứng đầu menu và in đậm. Click vào chỗ trống của danh sách SHALL bỏ selection; chuột phải vào chỗ trống SHALL mở menu của thư mục đang xem với New folder, New file, Upload here…, Refresh, Copy path và, với SSH, Open in Shell. Menu của thư mục SHALL có "Follow logs in it" (Follow glob `<thư mục>/*.log`, file mới khớp cũng được đọc). Thư mục chưa có file `.log` nào SHALL được chờ: Device Files SHALL hiện dòng "Waiting for *.log in <thư mục>…" có nút Cancel, xem lại thư mục theo "Look for new files every", và mở Live Log Space khi file `.log` đầu tiên xuất hiện; mất kết nối SHALL dừng việc chờ. Dòng đã chọn SHALL có nền màu nhấn, khác với viền của con trỏ dòng. Chuyển sang thư mục khác SHALL bỏ selection. Follow và Open a copy SHALL chỉ áp dụng cho các file đã chọn. Download, Delete, Permissions… và kéo ra ngoài SHALL áp dụng cho mọi thứ đã chọn, kể cả thư mục. Thanh dưới SHALL ghi số dòng đã chọn kèm nút Clear, và nút Follow SHALL ghi số file, ví dụ "Follow 3 files".

#### Scenario: Click chỉ chọn
- **WHEN** người dùng click thư mục `old/`
- **THEN** `old/` được chọn, và danh sách vẫn ở thư mục hiện tại

#### Scenario: Double-click mở
- **WHEN** người dùng double-click `old/`
- **THEN** danh sách chuyển vào `old/`

#### Scenario: Double-click một file
- **WHEN** người dùng double-click `config.yaml` trên một Device SSH
- **THEN** `config.yaml` được Edit trong editor của máy, và không có gì được Follow

#### Scenario: Double-click một file nén
- **WHEN** người dùng double-click `app.log.gz`
- **THEN** một Remote Copy của `app.log.gz` mở trong Static Log Space, và không có gì được Follow

#### Scenario: Chọn một khoảng
- **WHEN** người dùng click `app.log` rồi Shift-click `app.log.3`
- **THEN** `app.log`, `app.log.1`, `app.log.2`, `app.log.3` đều được chọn, và nút ghi "Follow 4 files"

#### Scenario: Thư mục đã chọn không được đọc
- **WHEN** người dùng chọn thư mục `old/` và Cmd-click file `app.log`
- **THEN** thanh chọn ghi "2 selected · 1 file to read", và Follow chỉ theo dõi `app.log`

#### Scenario: Menu tại con trỏ
- **WHEN** người dùng chuột phải vào giữa tên `app.log`
- **THEN** menu hiện ở vị trí chuột, với "Edit…" in đậm ở đầu (với Device không phải SSH là "Open a copy")

#### Scenario: Chuột phải chỗ trống
- **WHEN** người dùng chuột phải vào khoảng trống dưới dòng cuối
- **THEN** selection không đổi, và menu có New folder, New file, Upload here…, Refresh, Copy path cho thư mục đang xem

#### Scenario: Chờ file log đầu tiên
- **WHEN** người dùng chọn "Follow logs in it" trên `/var/log/newapp/`, nơi chưa có file `.log` nào
- **THEN** Device Files hiện "Waiting for *.log in /var/log/newapp/…" có nút Cancel, chưa mở Live Log Space nào
- **AND WHEN** `newapp.log` xuất hiện trong thư mục đó
- **THEN** trong vòng một chu kỳ "Look for new files every", hệ thống mở Live Log Space theo dõi glob `/var/log/newapp/*.log`, và dòng chờ biến mất

#### Scenario: Chuột phải ngoài selection
- **WHEN** `app.log` và `worker.log` đang được chọn, và người dùng chuột phải vào `access.log`
- **THEN** chỉ `access.log` còn được chọn, và menu của nó hiện ra

### Requirement: Bàn phím trong danh sách
Khi danh sách Device Files có focus, danh sách SHALL có con trỏ dòng và nhận các phím: ↑/↓ di con trỏ và chọn riêng dòng đó; Shift+↑/↓ mở rộng selection từ dòng neo; Ctrl+Space (⌘Space trên Mac, và ⌥Space vì Spotlight thường giữ ⌘Space) thêm hoặc bỏ dòng dưới con trỏ, và Space trơn SHALL NOT làm gì; Home/End tới dòng đầu, dòng cuối; PageUp/PageDown đi số dòng mà danh sách đang hiện, trừ một; gõ chữ SHALL nhảy tới dòng đầu tiên có tên bắt đầu bằng các chữ gõ trong vòng 1 giây, không phân biệt hoa thường; Enter (cả ⌘↓) mở thư mục nếu selection là đúng một thư mục, một file thì làm như double-click (Edit với SSH), nhiều file thì Open a copy từng file; Alt+↑ và ⌘↑ lên một thư mục, và trên Windows và Linux Backspace cũng vậy (trên Mac Backspace SHALL NOT làm gì); Alt+←/→ (⌘[ / ⌘] trên Mac) đi Back/Forward; F5 (⌘R trên Mac) làm mới; Delete và ⌘⌫ mở hộp Delete…; F2 đổi tên dòng dưới con trỏ; ⌘A chọn mọi dòng đang hiện; Esc bỏ selection; ⌘C copy đường dẫn các dòng đã chọn, mỗi đường dẫn một dòng. Các phím này SHALL NOT có tác dụng khi focus đang ở Device Shell, ô đường dẫn hay ô Filter.

#### Scenario: Xoá bằng bàn phím
- **WHEN** danh sách có focus, con trỏ ở `tmp.log`, và người dùng nhấn Delete
- **THEN** hộp "Delete tmp.log from prod-2?" hiện ra, và chưa có gì bị xoá

#### Scenario: Gõ để nhảy tới tên
- **WHEN** danh sách có focus và người dùng gõ nhanh `wo`
- **THEN** con trỏ và selection nhảy tới `worker.log`

#### Scenario: Backspace trên Mac
- **WHEN** trên Mac, danh sách có focus và người dùng nhấn phím delete (Backspace)
- **THEN** Files vẫn ở thư mục hiện tại, và không có gì bị xoá

#### Scenario: Phím không lọt sang Shell
- **WHEN** người dùng đang gõ trong Device Shell và nhấn Backspace
- **THEN** Shell nhận Backspace, và Files không lên thư mục cha

### Requirement: Open in Shell
Với SSH, menu ⋯ của một thư mục và thanh công cụ (cho thư mục đang xem) SHALL có "Open in Shell". Mục này gõ `cd '<thư mục>'` cùng Enter vào Device Shell rồi focus Shell. Dấu `'` trong đường dẫn SHALL được escape. Tooltip SHALL ghi rằng lệnh được gõ vào Shell như người dùng tự gõ.

#### Scenario: cd tới thư mục có dấu cách
- **WHEN** người dùng chọn Open in Shell ở thư mục `/srv/my app/`
- **THEN** Shell nhận `cd '/srv/my app/'` cùng Enter và được focus

### Requirement: New file
Thanh công cụ SHALL có nút icon New file. Nút chèn một dòng mới đang sửa tên giống New folder (xem "Sửa tên trên dòng"), và Enter SHALL tạo một file trống trong thư mục đang xem. Tên đã có SHALL bị từ chối và ghi "<tên> already exists", không ghi đè.

#### Scenario: Tạo file trống
- **WHEN** người dùng bấm New file, gõ `notes.txt` rồi Enter ở `/home/deploy/`
- **THEN** `notes.txt` (0 B) xuất hiện trong danh sách

### Requirement: Sửa tên trên dòng
Rename… (F2) SHALL biến tên của dòng thành ô sửa ngay trên dòng, chọn sẵn phần tên không gồm đuôi. New folder và New file SHALL chèn một dòng mới ở đầu các thư mục hoặc file, đang sửa với tên "New folder" hoặc "untitled.txt" được chọn sẵn. Enter SHALL lưu. Esc SHALL huỷ: Rename giữ tên cũ, New bỏ dòng mới. Click ra ngoài SHALL lưu Rename và huỷ New. Tên đã có SHALL bị từ chối với "<tên> already exists" ngay dưới ô, và ô vẫn mở. Không có ô tên nào nằm phía trên danh sách.

#### Scenario: Đổi tên trên dòng
- **WHEN** người dùng nhấn F2 ở `app.log`, gõ `app-old` rồi Enter
- **THEN** dòng đó thành `app-old.log`, và danh sách không bị đẩy xuống lúc đang sửa

#### Scenario: Huỷ New folder
- **WHEN** người dùng bấm New folder rồi nhấn Esc
- **THEN** dòng "New folder" biến mất, và không có gì được tạo trên Device

### Requirement: Dialog nổi cho các câu hỏi
Hộp Delete? và hộp trùng tên SHALL là dialog nổi giữa panel Files, không phải hộp chen vào panel. Khi dialog mở, danh sách SHALL NOT nhận chuột hay phím, nhưng Device Shell SHALL vẫn dùng được. Enter SHALL chọn nút chính, Esc SHALL là Cancel. Tiến độ "Deleting… 12/40" kèm Stop SHALL là một dòng trong panel vì không cần trả lời.

#### Scenario: Hỏi xoá không làm nhảy danh sách
- **WHEN** người dùng nhấn Delete ở `tmp.log`
- **THEN** dialog "Delete tmp.log from prod-2?" hiện nổi, và các dòng của danh sách giữ nguyên vị trí

### Requirement: Back, Forward và thư mục vừa rời
Mỗi Device SHALL nhớ các thư mục đã đi trong lần mở app này. Back SHALL về thư mục trước, Forward SHALL đi lại. Lên thư mục cha, Back hay Forward SHALL chọn sẵn và cuộn tới thư mục vừa rời, nếu nó có trong danh sách.

#### Scenario: Lên rồi xuống tiếp
- **WHEN** người dùng ở `/var/log/api/` nhấn Alt+↑
- **THEN** Files liệt kê `/var/log/`, và `api/` được chọn và có con trỏ

#### Scenario: Back
- **WHEN** người dùng đi từ `/var/log/api/` sang `/home/deploy/` rồi nhấn Alt+←
- **THEN** Files quay lại `/var/log/api/`

### Requirement: Ô đường dẫn và breadcrumb
Khi không có focus, ô đường dẫn SHALL hiện breadcrumb: mỗi đoạn của đường dẫn bấm được để tới thư mục đó. Click vào chỗ trống của ô hoặc ⌘L SHALL biến nó thành ô chữ với cả đường dẫn được chọn. Gõ một thư mục SHALL chỉ chuyển tới đó khi nhấn Enter. Khi gõ, ô SHALL gợi ý các thư mục con khớp với đoạn cuối, và Tab SHALL hoàn tất tên. Glob trong thư mục đang xem SHALL làm mờ các file không khớp ngay khi gõ. Esc SHALL trả lại đường dẫn hiện tại.

#### Scenario: Bấm một đoạn của breadcrumb
- **WHEN** người dùng ở `/var/log/api/` và bấm đoạn `log`
- **THEN** Files liệt kê `/var/log/`

#### Scenario: Gõ không liệt kê ngay
- **WHEN** người dùng gõ `/var/log/ng` và chưa nhấn Enter
- **THEN** danh sách vẫn ở thư mục cũ, và `nginx/` được gợi ý dưới ô

### Requirement: Một SFTP session cho các thao tác duyệt
Với một Device SSH đã kết nối, list, mkdir, rename, delete, chmod, tạo file và stat SHALL dùng chung một SFTP session, không mở channel mới cho mỗi lần. Khi session hỏng, app SHALL mở session mới và thử lại thao tác đúng một lần trước khi báo lỗi. Disconnect SHALL đóng session.

#### Scenario: Duyệt nhiều thư mục liên tiếp
- **WHEN** người dùng mở lần lượt 5 thư mục trên một Device
- **THEN** chỉ có một subsystem sftp được mở cho các lần liệt kê đó

### Requirement: Upload và Download có chữ
Trên thanh công cụ của Device Files, Upload và Download SHALL có icon kèm chữ "Upload", "Download". Các nút khác (New folder, New file, Delete, Open in Shell, Follow Shell folder, Refresh) SHALL là icon có tooltip.

#### Scenario: Thấy ngay nút tải lên
- **WHEN** người dùng mở Files của "prod-2"
- **THEN** thanh công cụ có nút ghi "Upload" và nút ghi "Download"

### Requirement: Follow từ Files vào đâu
Setting "Follow from Files" (Settings › Live & remote › Devices) SHALL có hai lựa chọn: "A new Live Log Space" (mặc định) và "The open Live Log Space of the Device". Với lựa chọn thứ hai, Follow, "Follow N files" và "Follow logs in it" trong Device Files SHALL thêm file vào Live Log Space mới nhất đang có tab mở và đang theo dõi Device đó; không có Live Log Space nào như vậy thì SHALL tạo cái mới.

#### Scenario: Thêm vào Log Space đang mở
- **WHEN** "Follow from Files" là "The open Live Log Space of the Device", Live Log Space "prod-2" đang mở và theo dõi `new.log` của prod-2, và người dùng chọn `app.log` rồi bấm Follow
- **THEN** `app.log` được thêm vào "prod-2", không có Live Log Space mới

