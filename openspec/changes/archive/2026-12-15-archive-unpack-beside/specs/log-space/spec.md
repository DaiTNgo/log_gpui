## MODIFIED Requirements

### Requirement: Nhận file khi mở
Thư mục được mở SHALL được mở rộng một cấp và chỉ lấy file text. File binary SHALL NOT được thêm và SHALL được báo trong Open Files kèm cảnh báo "Not a text file". Archive SHALL được giải nén ra cạnh nó theo spec `archive-unpack`, và các Unpacked File của nó SHALL được mở như file local. Archive SHALL chỉ mở được thành Static Log Space; mở Archive khi đang chọn Live SHALL báo "Archives can only be opened as Static". Static Log Space mở từ đúng một Archive SHALL được đặt tên theo Archive, bỏ đuôi nén (`foo.zip` thành "foo", `logs.tar.gz` thành "logs").

#### Scenario: Mở thư mục
- **WHEN** người dùng mở thư mục `logs/` chứa `a.log`, `b.log` và thư mục con `old/`
- **THEN** một Log Space "logs" có `a.log` và `b.log` được tạo, không có file nào trong `old/`

#### Scenario: Mở Archive
- **WHEN** người dùng mở `~/Downloads/bundle.zip` chứa `var/log/app.log`
- **THEN** `~/Downloads/bundle/var/log/app.log` có trên đĩa, và Static Log Space "bundle" chứa file đó được tạo

#### Scenario: File binary
- **WHEN** người dùng chọn `api.log` cùng `core.dump` có byte NUL
- **THEN** Open Files báo `core.dump` "Not a text file" và chỉ mở `api.log`

### Requirement: Thả file vào cửa sổ tạo Static Log Space
Thả file hoặc thư mục vào cửa sổ SHALL tạo ngay một Static Log Space chứa mọi file đã thả, theo cùng quy tắc nhận file như khi mở.
- Nếu đã có một Static Log Space chứa đúng các file đó (không thêm, không thiếu, không kể thứ tự), hệ thống SHALL mở Log Space đó thay vì tạo mới, và status bar SHALL hiện "Opened the existing Log Space <tên>" kèm "Make a new one". Bấm "Make a new one" SHALL tạo Log Space mới như khi chưa có. Quy tắc này cũng SHALL áp dụng khi mở file bằng Open picker vào một Log Space mới, và khi mở file từ dòng lệnh.
- Tên SHALL là tên gợi ý, theo cùng quy tắc tự tăng số; người dùng đổi được sau qua menu chuột phải.
- Archive SHALL được giải nén xong rồi mới tạo Log Space. Trong lúc giải nén, status bar SHALL hiện tiến độ theo spec `archive-unpack`.
- Nếu không có file nào, hoặc có ít nhất một file không thêm được (không phải text, quá lớn, không đọc được, Archive không có file text), hệ thống SHALL NOT tạo Log Space. Thay vào đó, hệ thống SHALL mở Open Files với danh sách đã thả và lỗi của từng file.
- Khi đang có dialog khác mở, thả file SHALL bị bỏ qua.

#### Scenario: Thả một file
- **WHEN** không có dialog nào mở và người dùng thả `api.log` vào cửa sổ
- **THEN** Static Log Space "api.log" chứa `api.log` được tạo, được mở, và không có dialog nào hiện ra

#### Scenario: Thả nhiều file
- **WHEN** người dùng thả `api.log` cùng `worker.log`
- **THEN** một Static Log Space "api.log" chứa cả hai file được tạo ("api.log 2" nếu đã có), có chevron trên sidebar

#### Scenario: Thả lại đúng các file đã có
- **WHEN** Static Log Space "payments" chứa `api.log` và `worker.log`, và người dùng thả `worker.log` cùng `api.log`
- **THEN** "payments" được mở, không có Log Space mới, và status bar hiện "Opened the existing Log Space payments" kèm "Make a new one"

#### Scenario: Thả Archive
- **WHEN** người dùng thả `logs.tar.gz` chứa `a.log` và `b.log`
- **THEN** status bar hiện tiến độ giải nén, rồi `logs/a.log` và `logs/b.log` có trên đĩa cạnh `logs.tar.gz`, và một Static Log Space "logs" chứa hai file đó được tạo

#### Scenario: Có file không dùng được
- **WHEN** người dùng thả `api.log` cùng `core.dump` có byte NUL
- **THEN** không Log Space nào được tạo, và Open Files mở với `api.log` và `core.dump` kèm cảnh báo "Not a text file"

### Requirement: Loại file theo loại Log Space
Hệ thống SHALL quy định loại file theo loại Log Space:
- Static Log Space SHALL chỉ chứa file có sẵn trên đĩa (Unpacked File cũng là file local) và Remote Copy.
- Live Log Space SHALL chỉ chứa file local có sẵn trên đĩa, Remote File, Live Glob và Remote Command; nó SHALL NOT chứa Remote Copy.
- Mở một Archive SHALL chỉ thêm Unpacked File của nó vào Static Log Space. Một Unpacked File người dùng tự chọn như file local SHALL được nhận vào Live Log Space như mọi file local.

#### Scenario: Menu của Static
- **WHEN** người dùng chuột phải lên một Static Log Space
- **THEN** menu có "Add files…" và không có "Follow other files…"

#### Scenario: Menu của Live
- **WHEN** người dùng chuột phải lên một Live Log Space
- **THEN** menu có "Follow other files…" và không có "Add files…"

#### Scenario: Open in full tạo Remote Copy trong Static
- **WHEN** người dùng chọn "Open in full" trên Remote File `web1:/app/app.log` của một Live Log Space
- **THEN** Remote Copy `web1:/app/app.log` được thêm vào một Static Log Space, không vào Live Log Space đó

### Requirement: File trên đĩa chỉ đọc
Hệ thống SHALL NOT sửa, đổi tên hay xóa file local của Static Log Space hay Live Log Space trên đĩa, kể cả Unpacked File. Gỡ file khỏi Log Space, hay Remove Log Space, SHALL chỉ bỏ nó khỏi danh sách. Archive SHALL NOT bị sửa; việc ghi duy nhất hệ thống làm khi mở Archive là tạo Unpacked File mới cạnh nó, theo spec `archive-unpack`.

#### Scenario: Gỡ file
- **WHEN** người dùng chọn "Remove from Log Space" trên `api.log`
- **THEN** `api.log` biến mất khỏi Log Space, file trên đĩa vẫn còn nguyên, và các Marker của nó bị bỏ

#### Scenario: Remove Log Space từ Archive
- **WHEN** người dùng Remove Static Log Space "bundle" mở từ `bundle.zip`, và thông báo Undo đóng
- **THEN** folder `bundle/` cạnh `bundle.zip` và mọi file trong đó vẫn còn nguyên

#### Scenario: Gỡ file cuối cùng
- **WHEN** người dùng gỡ file duy nhất của một Static Log Space
- **THEN** hệ thống hỏi trước, rồi xoá luôn Log Space đó vì không có Log Space rỗng; file trên đĩa vẫn còn

### Requirement: Hành động theo loại file
Thanh trên của tab log SHALL có, ở góc phải, nút Pause/Resume và Clear (chỉ khi thứ đang xem có file live). Menu ⋯ của dock Log Spaces và menu chuột phải trên sidebar của cùng Log Space hay file SHALL có cùng các mục, cùng thứ tự, chia ba nhóm cách nhau bằng dấu ngăn:
1. Nguồn: Add files…; Follow other files…, Reconnect, Open Device.
2. File: Download, "Save output as .log…", "Download remote files…", Open in new Log Space, Reveal in Finder, Copy path hoặc "Copy command", submenu "Log Format".
3. Rename…, Remove.

Menu SHALL NOT có Pause/Resume, Clear hay Load more: các việc đó chỉ ở thanh trên, trong view và Command Palette. Dòng trên sidebar SHALL NOT có icon hành động. Mục nào không áp dụng SHALL bị bỏ hẳn, SHALL NOT hiện mờ; nhóm không còn mục nào SHALL NOT để lại dấu ngăn:
- Remote File và file do Live Glob tìm thấy: Download (Open in full thành Remote Copy), Open in new Log Space, Copy path.
- Remote Command: "Save output as .log…", Open in new Log Space, "Copy command".
- File local, kể cả Unpacked File: Open in new Log Space, Reveal in Finder, Copy path, submenu "Log Format". Với Unpacked File, Reveal in Finder SHALL chọn chính Unpacked File (không phải Archive) và Copy path SHALL chép đường dẫn của nó.
- File đã mất (gone): chỉ Copy path, Rename và Remove from Log Space.
- Dòng của một Static Log Space: "Add files…", Rename, "Remove Log Space…".
- Dòng của một Live Log Space: "Follow other files…"; Reconnect chỉ khi có file của nó đang mất kết nối; Open Device chỉ khi nó đọc từ một Device còn trong danh sách Device; "Download remote files…" khi có từ hai file và có Remote File; Rename, "Remove Log Space…".
- Log Space nhiều file SHALL NOT có Open in new Log Space trên dòng của Log Space.

Log Space một file SHALL có các mục của dòng Log Space cùng các mục của file đó, trừ Open in new Log Space. Mọi mục SHALL tác động lên Log Space hay file của dòng được bấm, kể cả khi nó không phải tab đang mở. Clear SHALL chỉ bỏ dòng đã nhận khỏi view, SHALL NOT đụng tới file thật.

#### Scenario: Remote File trong Log Space nhiều file
- **WHEN** người dùng chuột phải lên `app 2.log` (prod-2) của "api-prod"
- **THEN** menu có Download, Open in new Log Space, Copy path, Rename… và Remove from Log Space, theo thứ tự đó, giống hệt menu ⋯ khi dòng `app 2.log` đang được chọn

#### Scenario: Menu không lặp nút của thanh trên
- **WHEN** người dùng chuột phải lên Live Log Space "api-prod" đang có Remote File
- **THEN** menu không có Pause, Resume, Clear hay Load more, và thanh trên của tab "api-prod" vẫn có Pause và Clear

#### Scenario: File local Static
- **WHEN** người dùng mở `db.log.1.gz` và mở menu ⋯
- **THEN** thanh trên không có Pause hay Clear, và menu có Add files…, Reveal in Finder, Copy path, Log Format (submenu), Rename… và Remove Log Space…, theo thứ tự đó

#### Scenario: Menu của Unpacked File
- **WHEN** người dùng chuột phải lên `app.log` trong Static Log Space "bundle" có hai file, mở từ `~/Downloads/bundle.zip`
- **THEN** menu có Open in new Log Space, Reveal in Finder, Copy path, Log Format (submenu), Rename… và Remove from Log Space, không có "Extract this file…"; Reveal in Finder chọn `~/Downloads/bundle/var/log/app.log`, và Copy path chép đúng đường dẫn đó

#### Scenario: Add files vào Static Log Space
- **WHEN** người dùng chuột phải lên Static Log Space "Checkout" và chọn "Add files…"
- **THEN** Open Files mở với đích đã chọn sẵn là "Checkout", và file được chọn ở đó thêm vào "Checkout"

#### Scenario: Dòng file không có Add files
- **WHEN** người dùng chuột phải lên `a.log` trong Static Log Space "Checkout" có hai file
- **THEN** menu không có "Add files…"

#### Scenario: Reconnect khi mất kết nối
- **WHEN** kết nối tới `prod-2` bị mất, và người dùng chuột phải lên "api-prod" rồi chọn Reconnect
- **THEN** mọi file đang mất kết nối của "api-prod" thử kết nối lại ngay, không chờ hết thời gian đếm ngược

#### Scenario: Không có Reconnect khi đang kết nối
- **WHEN** mọi file của "api-prod" đang nhận dòng bình thường, và người dùng chuột phải lên "api-prod"
- **THEN** menu không có Reconnect

#### Scenario: Reconnect trên Log Space không mở
- **WHEN** tab đang mở là "Checkout", "api-prod" đang mất kết nối, và người dùng chuột phải lên "api-prod" rồi chọn Reconnect
- **THEN** "api-prod" thử kết nối lại, và "Checkout" không đổi

#### Scenario: Open Device
- **WHEN** người dùng chuột phải lên "api-prod" (đọc từ `prod-2`) và chọn Open Device
- **THEN** tab của Device `prod-2` mở ra

#### Scenario: Live Log Space local không có Open Device
- **WHEN** người dùng chuột phải lên một Live Log Space chỉ chứa `api.log` và `worker.log` trên máy này
- **THEN** menu không có Open Device và không có Reconnect

#### Scenario: Clear không đụng file
- **WHEN** người dùng bấm Clear ở thanh trên khi đang xem `app 2.log`
- **THEN** các dòng đã nhận biến khỏi view, và file `/var/log/api/app.log` trên prod-2 không đổi
