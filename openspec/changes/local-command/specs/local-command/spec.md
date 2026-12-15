## ADDED Requirements

### Requirement: Thêm Local Command từ dialog New Log Space
Dialog New Log Space, khi chọn Live và phía "this computer", SHALL có ô **Command** và ô **Folder** bên cạnh phần chọn file. Ô Folder SHALL mặc định là thư mục của Project nếu Project có thư mục, nếu không thì là thư mục home. Restart on exit SHALL mặc định tắt. Dialog SHALL cho chọn Command Preset như khi thêm Remote Command. Local Command đã thêm SHALL hiện trong Recent Opens. Source Column và File View SHALL gọi nó là `$ <lệnh>`.

#### Scenario: Thêm một Local Command
- **WHEN** người dùng chọn Live, phía "this computer", gõ `npm run dev` vào ô Command, để Folder là thư mục của Project rồi bấm Follow
- **THEN** một Live Log Space mới có nguồn `$ npm run dev`, lệnh chạy trong thư mục của Project, và các dòng output hiện trong view

#### Scenario: Thêm vào Live Log Space local đang mở
- **WHEN** Live Log Space "dev" đang theo dõi `api.log` trên máy này, và người dùng thêm Local Command `cargo run` vào "dev"
- **THEN** dòng của `api.log` và của `$ cargo run` hiện trên cùng một timeline

#### Scenario: Recent Opens
- **WHEN** người dùng đã thêm `$ npm run dev`, rồi mở lại Recent Opens
- **THEN** có một mục cho `$ npm run dev` cùng thư mục của nó, và một click mở lại đúng như vậy

### Requirement: Local Command chạy như Remote Command
Local Command SHALL chạy qua shell mặc định của người dùng: `$SHELL -lc "<lệnh>"` trên macOS (không có `$SHELL` thì `/bin/zsh`), PowerShell trên Windows. Lệnh SHALL chạy không có terminal, stdin SHALL đóng ngay, stdout và stderr SHALL được đọc qua hai pipe riêng. Mỗi lần chạy SHALL là một Run, Run mới SHALL bắt đầu một Generation từ dòng 1, và mỗi dòng SHALL có Stream `stdout` hoặc `stderr`. Restart, Restart on exit, sửa lệnh tại chỗ, Command Preset và Resume By Time SHALL hoạt động như ở Remote Command. Lệnh kết thúc SHALL hiện "Exited (code N)" và nút Restart.

#### Scenario: Dòng stderr
- **WHEN** `$ cargo run` in một cảnh báo ra stderr
- **THEN** dòng đó có Stream `stderr`, và cột Stream lọc được theo nó

#### Scenario: Restart
- **WHEN** `$ npm run dev` đang chạy và người dùng bấm Restart
- **THEN** cả cây tiến trình của Run cũ bị dừng, một Break được vẽ, và Run mới đánh số từ dòng 1

#### Scenario: Lệnh tự kết thúc
- **WHEN** `$ cargo test` chạy xong với mã thoát 101
- **THEN** các dòng vẫn còn, trạng thái là "Exited (code 101)", và có nút Restart

### Requirement: Bỏ mã màu ANSI
Mã ANSI (màu, đậm, xoá dòng) trong output của Local Command SHALL bị bỏ khỏi text của dòng trước khi lưu. App SHALL NOT tự đặt biến môi trường nào để đổi cách chương trình in ra. Dialog SHALL có một gợi ý ngắn rằng một số chương trình gom output khi không chạy trên terminal, và cách tắt (ví dụ `PYTHONUNBUFFERED=1`).

#### Scenario: Output có màu
- **WHEN** chương trình in `\x1b[32mready\x1b[0m in 120 ms`
- **THEN** MESSAGE của dòng là `ready in 120 ms`

### Requirement: Không tự chạy khi mở app
Mở app SHALL NOT chạy Local Command nào. Tab của một Live Log Space có Local Command SHALL hiện trạng thái "Stopped" và nút Run, không có dòng nào của Run trước. Lệnh SHALL chỉ chạy khi người dùng bấm Run. Các nguồn khác của cùng Log Space (Local Live File) SHALL vẫn được đọc như thường.

#### Scenario: Mở lại app
- **WHEN** người dùng thoát app khi `$ npm run dev` đang chạy, rồi mở lại app
- **THEN** tab "dev" hiện `$ npm run dev` ở trạng thái "Stopped" với nút Run, và không có tiến trình `npm` nào được khởi động

#### Scenario: Bấm Run
- **WHEN** sau đó người dùng bấm Run
- **THEN** lệnh chạy thành một Run mới, đánh số từ dòng 1

### Requirement: Dừng cả cây tiến trình
Khi đóng tab cuối của Log Space, khi bỏ Local Command khỏi Log Space, khi Stop, Restart hoặc khi thoát app, app SHALL dừng tiến trình của lệnh và mọi tiến trình nó đã khởi động: trên macOS bằng process group (SIGTERM, rồi SIGKILL nếu sau 3 giây vẫn còn), trên Windows bằng Job Object có kill-on-close.

#### Scenario: Server dev có tiến trình con
- **WHEN** `$ npm run dev` đã khởi động `node` và `esbuild`, và người dùng đóng tab cuối của "dev"
- **THEN** cả `npm`, `node` và `esbuild` đều dừng, và cổng mà server dev chiếm được giải phóng

#### Scenario: Thoát app
- **WHEN** người dùng thoát app khi `$ cargo run` đang chạy
- **THEN** tiến trình của `cargo run` và các tiến trình con của nó dừng trước khi app thoát

### Requirement: Luôn đọc khi còn tab mở
Một Live Log Space có Local Command SHALL đọc liên tục khi còn một tab của nó đang mở, kể cả khi tab đó không được hiện. Nó SHALL NOT thành Warm hay Dormant, SHALL hiện dấu Watch với tooltip giải thích, SHALL NOT có công tắc Watch và SHALL NOT tính vào giới hạn 3 tab Watch.

#### Scenario: Chuyển sang tab khác
- **WHEN** tab "dev" có `$ npm run dev`, và người dùng chuyển sang tab "api-prod"
- **THEN** `npm run dev` vẫn chạy, các dòng mới vẫn được nhận, và tab "dev" hiện dấu Watch

### Requirement: Quyền của agent với Local Command
Agent có quyền đọc SHALL đọc được các dòng của Local Command như mọi nguồn khác. Agent có "Allow control" SHALL được Run, Restart và Stop một Local Command đã có trong Log Space. Agent SHALL NOT thêm Local Command và SHALL NOT sửa lệnh của Local Command, ở bất kỳ mức quyền nào.

#### Scenario: Agent chạy lại lệnh của người dùng
- **WHEN** "Allow control" đang bật, và agent gọi Restart cho `$ npm run dev` mà người dùng đã thêm
- **THEN** lệnh chạy lại như khi người dùng bấm Restart

#### Scenario: Agent tự thêm lệnh
- **WHEN** agent tìm cách thêm Local Command `rm -rf build`
- **THEN** lời gọi bị từ chối với lý do agent không được chạy lệnh do nó tự viết
