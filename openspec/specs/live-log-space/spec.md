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

