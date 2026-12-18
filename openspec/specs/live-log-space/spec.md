# live-log-space Specification

## Purpose
Live Log Space theo dõi file đang được ghi từ một nơi (máy này hoặc một Device) trên một timeline, với Live/Pause, Follow và Generation.
## Requirements
### Requirement: Một Live Log Space chỉ lắng nghe ở một nơi
Một Live Log Space SHALL theo dõi file từ đúng một nơi: hoặc các file local trên máy này, hoặc Remote File và Remote Command trên đúng một Device. Live Log Space SHALL NOT trộn nhiều Device, và SHALL NOT trộn file local với file trên Device. Bộ chọn file SHALL chỉ cho thêm vào một Live Log Space những file trên Device của nó; Live Log Space của Device khác SHALL hiện mờ với lý do. Mọi file của space SHALL hiện trên cùng một timeline. Live/Pause và Follow SHALL áp cho mọi file của space. Status bar SHALL ghi tên Device của space (ví dụ "Live · prod-2").

#### Scenario: Thêm file của Device khác
- **WHEN** "api-prod" lắng nghe trên `prod-2`, và người dùng chọn `prod-1:/var/log/api/app.log` trong bộ chọn file
- **THEN** "api-prod" hiện mờ với lý do "listens to prod-2 only", và file chỉ thêm được vào một Live Log Space mới

#### Scenario: Trộn trên một timeline
- **WHEN** "api-prod" có `prod-2:/var/log/api/app.log` và `prod-2:/var/log/api/worker.log`, và cả hai file có dòng mới
- **THEN** dòng mới của cả hai file xuất hiện trên một timeline, theo thời gian

#### Scenario: Device mất kết nối
- **WHEN** kết nối tới `prod-2` bị mất
- **THEN** mọi file của "api-prod" có Break "disconnected", và status bar ghi "Reconnecting prod-2"

### Requirement: Thao tác chỉ của Remote File
Load more, Open in full, Live Window, Back to Live Window, số dòng đang giữ ("N lines held") và Clear SHALL chỉ có khi Live Log Space có ít nhất một Remote File, và SHALL chỉ tác động lên Remote File. Một file local SHALL NOT có các thao tác đó, kể cả trong File View của nó. Clear SHALL bỏ các dòng đang giữ của Remote File và SHALL NOT bỏ dòng nào của file local.

#### Scenario: Live space chỉ có file local
- **WHEN** người dùng mở Live Log Space chỉ chứa `api.log` và `worker.log`
- **THEN** thanh trên chỉ có Pause, không có Clear, và menu ⋯ không có Load more hay Download; status bar chỉ có Follow và trạng thái file, không có Live Window hay "N lines held"

#### Scenario: Clear trong space trên Device
- **WHEN** Live Log Space trên `web1` có `web1:/app/app.log`, và người dùng chọn Clear
- **THEN** các dòng đã nhận của `web1:/app/app.log` bị bỏ khỏi view, file trên `web1` không đổi

#### Scenario: File View của file local
- **WHEN** người dùng mở File View của `api.log` trong một Live Log Space có cả Remote File
- **THEN** status bar của File View không có Load more, Live Window hay Clear

### Requirement: Generation của file local
Khi một file local của Live Log Space bị rotate, bị thay, bị cắt ngắn hoặc bị ghi đè, hệ thống SHALL mở một Generation mới và SHALL vẽ một Break trước dòng đầu tiên của Generation mới. Break SHALL ghi lý do:
- "rotated": file ở đường dẫn là inode mới và file cũ vẫn còn dưới tên khác;
- "replaced": file ở đường dẫn là inode mới và file cũ đã bị xoá;
- "truncated": cùng inode nhưng file ngắn hơn phần đã đọc;
- "rewritten": cùng inode, phần đầu hoặc phần cuối đã đọc khác đi.

Dòng của Generation cũ SHALL còn đọc được sau Break "rotated" hoặc "replaced". Sau Break "truncated" hoặc "rewritten", dòng cũ SHALL bị bỏ, vì text của chúng không còn trên đĩa.

#### Scenario: Rotate kiểu logrotate
- **WHEN** `app.log` có 100 dòng được đổi tên thành `app.log.1`, và một `app.log` mới được tạo rồi ghi 3 dòng
- **THEN** view có 100 dòng cũ, một Break "rotated", rồi 3 dòng mới

#### Scenario: Thay bằng mv
- **WHEN** người dùng chạy `mv other.log app.log`
- **THEN** view giữ các dòng cũ của `app.log`, có một Break "replaced", rồi các dòng của `other.log`

#### Scenario: Ghi đè cùng inode
- **WHEN** người dùng chạy `cp bigger.log app.log` với `bigger.log` dài hơn và khác nội dung
- **THEN** các dòng cũ bị bỏ, view có Break "rewritten", rồi các dòng của `bigger.log`, và không dòng nào hiện nội dung đọc lệch

#### Scenario: copytruncate
- **WHEN** `app.log` bị cắt về 0 rồi được ghi tiếp
- **THEN** view có Break "truncated" rồi các dòng mới, và các dòng cũ không còn

### Requirement: Đóng Generation cũ khi rời tab
Khi tab của một Live Log Space thành Dormant, hệ thống SHALL đóng handle của các Generation cũ của file local, và chỉ giữ Generation hiện tại. Khi tab được mở lại, dòng của các Generation đã đóng SHALL NOT quay lại.

#### Scenario: Rời tab sau khi rotate
- **WHEN** `app.log` đã có một Break "replaced", người dùng chuyển sang tab khác, rồi quay lại
- **THEN** view chỉ có các dòng của `app.log` hiện tại, và file cũ đã xoá không còn bị app giữ mở

### Requirement: Đóng và mở lại tab của Live Log Space
Khi tab cuối cùng của một Live Log Space đóng (gồm tab của Log Space và File View của nó), hệ thống SHALL ngừng đọc các file của nó, bỏ Remote Cache của chúng, và trả kết nối tới Device nếu không còn tab nào mở dùng Device đó. Live Log Space SHALL vẫn nằm trên sidebar. Khi mở lại, hệ thống SHALL kết nối lại và đọc từng Remote File từ Starting Time của nó. Remote File đã Gone SHALL NOT quay lại. Live Glob SHALL đọc theo các file đang khớp lúc mở lại, kể cả Stopped Live Glob giữ trạng thái stopped.

#### Scenario: Đóng tab
- **WHEN** Live Log Space "Checkout" đọc `web1:/app/app.log` là tab duy nhất dùng `web1`, và người dùng đóng tab "Checkout"
- **THEN** kết nối tới `web1` đóng, Remote Cache của `app.log` bị xoá, và "Checkout" vẫn trên sidebar với tên mờ và không có chấm xanh

#### Scenario: Mở lại
- **WHEN** người dùng bấm "Checkout" sau khi đã đóng tab của nó
- **THEN** app kết nối lại `web1` và đọc `app.log` từ Starting Time của nó

#### Scenario: File Gone
- **WHEN** "Checkout" có Live Glob `*.log` từng mang `old.log` vào, `old.log` đã Gone, và người dùng đóng rồi mở lại tab "Checkout"
- **THEN** `old.log` không còn trong "Checkout", và các file đang khớp `*.log` được đọc


### Requirement: Giữ chỗ đang đọc khi không Follow
Khi Follow đang tắt, mỗi build mới của một Live Log Space SHALL giữ nguyên trên màn hình dòng log ở đầu view, và SHALL giữ Line Selection trên đúng các dòng log đã chọn. Dòng log được nhận diện theo file và vị trí của dòng trong file đó, SHALL NOT theo số row. Điều này SHALL đúng khi dòng mới của một file khác được trộn theo thời gian vào phía trên view, khi dòng cũ rời Live Window, và khi Load more đọc thêm dòng ở phía trên.
- Nếu một dòng đang hiện trong view đã rời Live Window, view SHALL tới dòng cũ nhất còn giữ, dưới Break báo rằng dòng cũ hơn đã rời đi.
- Nếu dòng đang chọn (dòng Inspector hiện) đã rời Live Window, nó SHALL chuyển tới dòng cũ nhất còn giữ. Những dòng của Line Selection đã rời SHALL bị bỏ khỏi Line Selection; nếu không còn dòng nào, Line Selection SHALL bị xoá.
- Số dòng mới hiện cạnh nút Follow SHALL chỉ đếm những dòng tới ở phía dưới dòng ở đầu view.
- Quy tắc này SHALL áp cho Log Space và cho File View của từng file. Khi Follow bật, view SHALL vẫn đứng ở dòng mới nhất như hiện nay.

#### Scenario: Dòng của file khác chen vào phía trên
- **WHEN** "api-prod" có `app.log` và `worker.log`, người dùng đã cuộn lên để `app.log` dòng 812 ở đầu view, và `worker.log` nhận dòng mới có thời gian sớm hơn dòng 812
- **THEN** `app.log` dòng 812 vẫn ở đầu view, và các dòng mới của `worker.log` nằm phía trên, ngoài màn hình

#### Scenario: Dòng đang chọn đứng yên
- **WHEN** Follow tắt, người dùng đã chọn `worker.log` dòng 40, và một build mới chèn 25 dòng phía trên dòng đó
- **THEN** Line Selection vẫn là `worker.log` dòng 40, và dòng đó vẫn ở cùng chỗ trên màn hình

#### Scenario: Dòng cũ rời Live Window
- **WHEN** Follow tắt, `app.log` vượt Live Window, và 10.000 dòng cũ nhất của nó bị bỏ, nhưng dòng ở đầu view vẫn còn giữ
- **THEN** view không nhảy: dòng ở đầu view vẫn là dòng đó

#### Scenario: Dòng đang hiện đã rời Live Window
- **WHEN** Follow tắt, view đang ở những dòng cũ nhất của `app.log`, và vài dòng trong số đó rời Live Window
- **THEN** view tới dòng cũ nhất còn giữ, và Break ở đầu view báo rằng dòng cũ hơn đã rời đi

#### Scenario: Follow bật
- **WHEN** Follow đang bật và dòng mới tới
- **THEN** view vẫn đứng ở dòng mới nhất

#### Scenario: Số dòng mới không đếm dòng chèn phía trên
- **WHEN** Follow tắt, và một build mới thêm 30 dòng phía trên dòng ở đầu view và 5 dòng phía dưới
- **THEN** số dòng mới tăng thêm 5

#### Scenario: File View
- **WHEN** người dùng mở File View của `app.log`, Follow tắt, và `app.log` vượt Live Window
- **THEN** dòng ở đầu File View vẫn là dòng đó, nếu dòng đó còn được giữ

### Requirement: Dòng cũ đọc thêm khi Received
Khi Row Order là Received, các dòng Load more đọc thêm và các Generation cũ đọc từ Rotated File SHALL được đặt thành một khối ở đầu list, trên mọi row đã có. Trong khối, các dòng SHALL theo thứ tự của file, và Generation cũ hơn SHALL đứng trên. Các row đã có SHALL giữ nguyên thứ tự.

#### Scenario: Load more
- **WHEN** Row Order là Received, `prod-1:app.log` và `prod-2:worker.log` đang live, và người dùng chọn Load more cho `app.log`
- **THEN** các dòng cũ của `app.log` hiện thành một khối ở đầu list, theo thứ tự dòng của file, và các row đã có không đổi thứ tự

### Requirement: Copy as one file
Live Log Space SHALL có hành động "Copy as one file". Hành động này ghi mọi dòng mà Live Window đang giữ, theo thứ tự đang hiện và không áp Filter hay Quick Hide, vào một file duy nhất tên `<tên Log Space>-<giờ copy>.log` trong thư mục dữ liệu của app, rồi mở file đó trong một Static Log Space mới. Text của mỗi dòng SHALL giữ nguyên. Một file đi kèm ẩn SHALL ghi Source File của từng dòng. Khi đọc file copy, app SHALL dùng file đi kèm để Source Column vẫn ghi đúng Source File gốc. Row Order của Static Log Space mới SHALL là File, nên các row giữ đúng thứ tự đã copy.

#### Scenario: Giữ thứ tự và nguồn
- **WHEN** Live Log Space "api-prod" ở Received có 3 000 dòng của `prod-1:app.log` và `prod-2:worker.log` xen kẽ, Filter đang ẩn mức DEBUG, và người dùng chọn "Copy as one file"
- **THEN** Static Log Space mới có một file với đủ 3 000 dòng theo đúng thứ tự đang hiện, và Source Column ghi `prod-1:app.log` hoặc `prod-2:worker.log` cho từng dòng

#### Scenario: Mở bằng công cụ khác
- **WHEN** người dùng mở file copy bằng một trình soạn thảo
- **THEN** file chỉ chứa text gốc của các dòng, không có tiền tố nào thêm vào
