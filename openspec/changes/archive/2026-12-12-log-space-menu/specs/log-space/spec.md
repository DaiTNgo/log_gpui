## MODIFIED Requirements

### Requirement: Loại file theo loại Log Space
Hệ thống SHALL quy định loại file theo loại Log Space:
- Static Log Space SHALL chỉ chứa file có sẵn trên đĩa, Archive Entry và Remote Copy.
- Live Log Space SHALL chỉ chứa file local có sẵn trên đĩa, Remote File, Live Glob và Remote Command; nó SHALL NOT chứa Archive Entry hay Remote Copy.

#### Scenario: Menu của Static
- **WHEN** người dùng chuột phải lên một Static Log Space
- **THEN** menu có "Add files…" và không có "Follow other files…"

#### Scenario: Menu của Live
- **WHEN** người dùng chuột phải lên một Live Log Space
- **THEN** menu có "Follow other files…" và không có "Add files…"

#### Scenario: Open in full tạo Remote Copy trong Static
- **WHEN** người dùng chọn "Open in full" trên Remote File `web1:/app/app.log` của một Live Log Space
- **THEN** Remote Copy `web1:/app/app.log` được thêm vào một Static Log Space, không vào Live Log Space đó

### Requirement: Hành động theo loại file
Thanh trên của tab log SHALL có, ở góc phải, nút Pause/Resume và Clear (chỉ khi thứ đang xem có file live). Menu ⋯ của dock Log Spaces và menu chuột phải trên sidebar của cùng Log Space hay file SHALL có cùng các mục, cùng thứ tự, chia ba nhóm cách nhau bằng dấu ngăn:
1. Nguồn: Add files…; Follow other files…, Reconnect, Open Device.
2. File: Download, "Save output as .log…", "Download remote files…", Open in new Log Space, "Extract this file…", Reveal in Finder, Copy path hoặc "Copy command", "Log Format…".
3. Rename…, Remove.

Menu SHALL NOT có Pause/Resume, Clear hay Load more: các việc đó chỉ ở thanh trên, trong view và Command Palette. Dòng trên sidebar SHALL NOT có icon hành động. Mục nào không áp dụng SHALL bị bỏ hẳn, SHALL NOT hiện mờ; nhóm không còn mục nào SHALL NOT để lại dấu ngăn:
- Remote File và file do Live Glob tìm thấy: Download (Open in full thành Remote Copy), Open in new Log Space, Copy path.
- Remote Command: "Save output as .log…", Open in new Log Space, "Copy command".
- File local: Open in new Log Space, Reveal in Finder, Copy path, "Log Format…".
- Archive Entry: "Extract this file…", Open in new Log Space, "Reveal logs.zip in Finder", Copy path.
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
- **THEN** thanh trên không có Pause hay Clear, và menu có Add files…, Reveal in Finder, Copy path, Log Format…, Rename… và Remove Log Space…, theo thứ tự đó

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
