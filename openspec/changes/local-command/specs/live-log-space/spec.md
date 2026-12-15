## MODIFIED Requirements

### Requirement: Một Live Log Space chỉ lắng nghe ở một nơi
Một Live Log Space SHALL theo dõi file từ đúng một nơi: hoặc các file local và Local Command trên máy này, hoặc Remote File và Remote Command trên đúng một Device. Live Log Space SHALL NOT trộn nhiều Device, và SHALL NOT trộn file local hoặc Local Command với file trên Device. Bộ chọn file SHALL chỉ cho thêm vào một Live Log Space những file trên Device của nó; Live Log Space của Device khác SHALL hiện mờ với lý do. Mọi file của space SHALL hiện trên cùng một timeline. Live/Pause và Follow SHALL áp cho mọi file của space. Status bar SHALL ghi tên Device của space (ví dụ "Live · prod-2").

#### Scenario: Thêm file của Device khác
- **WHEN** "api-prod" lắng nghe trên `prod-2`, và người dùng chọn `prod-1:/var/log/api/app.log` trong bộ chọn file
- **THEN** "api-prod" hiện mờ với lý do "listens to prod-2 only", và file chỉ thêm được vào một Live Log Space mới

#### Scenario: Trộn trên một timeline
- **WHEN** "api-prod" có `prod-2:/var/log/api/app.log` và `prod-2:/var/log/api/worker.log`, và cả hai file có dòng mới
- **THEN** dòng mới của cả hai file xuất hiện trên một timeline, theo thời gian

#### Scenario: Device mất kết nối
- **WHEN** kết nối tới `prod-2` bị mất
- **THEN** mọi file của "api-prod" có Break "disconnected", và status bar ghi "Reconnecting prod-2"

#### Scenario: File local và Local Command
- **WHEN** Live Log Space "dev" có `api.log` trên máy này và Local Command `$ npm run dev`
- **THEN** dòng của cả hai hiện trên một timeline, và "dev" không nhận được Remote File của Device nào

### Requirement: Thao tác chỉ của Remote File
Load more, Open in full, Live Window, Back to Live Window, số dòng đang giữ ("N lines held") và Clear SHALL chỉ có khi Live Log Space có ít nhất một Remote File, Remote Command hoặc Local Command, và SHALL chỉ tác động lên các nguồn đó. Load more và Open in full SHALL chỉ có cho Remote File. Một file local SHALL NOT có các thao tác đó, kể cả trong File View của nó. Clear SHALL bỏ các dòng đang giữ của Remote File, Remote Command và Local Command, và SHALL NOT bỏ dòng nào của file local.

#### Scenario: Live space chỉ có file local
- **WHEN** người dùng mở Live Log Space chỉ chứa `api.log` và `worker.log`
- **THEN** thanh trên chỉ có Pause, không có Clear, và menu ⋯ không có Load more hay Download; status bar chỉ có Follow và trạng thái file, không có Live Window hay "N lines held"

#### Scenario: Clear trong space trên Device
- **WHEN** Live Log Space trên `web1` có `web1:/app/app.log`, và người dùng chọn Clear
- **THEN** các dòng đã nhận của `web1:/app/app.log` bị bỏ khỏi view, file trên `web1` không đổi

#### Scenario: File View của file local
- **WHEN** người dùng mở File View của `api.log` trong một Live Log Space có cả Remote File
- **THEN** status bar của File View không có Load more, Live Window hay Clear

#### Scenario: Clear với Local Command
- **WHEN** Live Log Space "dev" có `api.log` và `$ npm run dev`, và người dùng chọn Clear
- **THEN** các dòng đã nhận của `$ npm run dev` bị bỏ khỏi view, lệnh vẫn chạy, và dòng của `api.log` còn nguyên
