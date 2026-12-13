## MODIFIED Requirements

### Requirement: Nhảy giữa các Bookmark
Hệ thống SHALL có hai Command "Navigate: Next Bookmark" và "Navigate: Previous Bookmark", có trong Command Palette và trang Keymap, với Shortcut mặc định `u` (Next) và `⇧U` (Previous). Hai Shortcut này SHALL chỉ chạy khi bàn phím ở Main View hoặc Bottom View, không ở một ô nhập chữ. Next Bookmark SHALL đặt dòng hiện tại vào dòng đầu của đoạn dòng liền nhau có thanh Bookmark ở Gutter, gần nhất phía sau dòng hiện tại; Previous Bookmark làm điều tương tự về phía trước. Khi chưa có dòng hiện tại, Next SHALL tìm từ dòng đầu và Previous từ dòng cuối. Dòng của mọi danh sách Bookmarks của Log Space SHALL được tính. Dòng tìm được SHALL được đưa vào tầm nhìn của Main View. Khi không còn Bookmark theo hướng đó, dòng hiện tại SHALL NOT đổi, status bar SHALL báo, và lệnh SHALL NOT quay vòng.

#### Scenario: Next Bookmark
- **WHEN** dòng hiện tại là 100, có Bookmark giữ các dòng 240 đến 260 và Bookmark khác giữ dòng 900, và người dùng chạy Next Bookmark
- **THEN** dòng hiện tại là 240 và dòng 240 nằm trong tầm nhìn

#### Scenario: Qua cả đoạn trong một lần
- **WHEN** dòng hiện tại là 240 trong Bookmark giữ 240 đến 260, và người dùng chạy Next Bookmark
- **THEN** dòng hiện tại là 900, không phải 241

#### Scenario: Previous Bookmark
- **WHEN** dòng hiện tại là 900 và người dùng chạy Previous Bookmark
- **THEN** dòng hiện tại là 240

#### Scenario: Hết Bookmark
- **WHEN** dòng hiện tại là 900, không có Bookmark nào sau đó, và người dùng chạy Next Bookmark
- **THEN** dòng hiện tại vẫn là 900 và status bar ghi "No Bookmark after this line"

#### Scenario: Bottom View đi theo
- **WHEN** người dùng chạy Next Bookmark và dòng tìm được có trong Focus Tab đang mở
- **THEN** dòng đó cũng là dòng hiện tại của Bottom View

#### Scenario: Phím u
- **WHEN** bàn phím ở Main View, dòng hiện tại là 100, có Bookmark giữ dòng 240, và người dùng nhấn `u`
- **THEN** dòng hiện tại là 240

#### Scenario: Gõ u trong Search
- **WHEN** con trỏ đang ở ô Search và người dùng gõ `u`
- **THEN** chữ `u` vào ô Search và dòng hiện tại không đổi

### Requirement: Nhảy giữa các Break
Hệ thống SHALL có hai Command "Navigate: Next Break" và "Navigate: Previous Break", có trong Command Palette và trang Keymap, với Shortcut mặc định `r` (Next) và `⇧R` (Previous), chỉ chạy khi bàn phím ở Main View hoặc Bottom View. Next Break SHALL đặt dòng hiện tại vào dòng ngay sau Break gần nhất phía sau dòng hiện tại, và SHALL đưa dòng đó vào tầm nhìn sao cho Break phía trên nó cũng thấy được; Previous Break làm điều tương tự về phía trước. Khi không còn Break theo hướng đó, dòng hiện tại SHALL NOT đổi, status bar SHALL báo, và lệnh SHALL NOT quay vòng. Hai Command này SHALL chỉ có trong Command Palette khi tab đang xem là Live Log Space.

#### Scenario: Next Break
- **WHEN** Live Log Space có Break "rotated" phía trên dòng 5 000, dòng hiện tại là 1 200, và người dùng chạy Next Break
- **THEN** dòng hiện tại là 5 000, và Break "rotated" nằm trong tầm nhìn ngay phía trên nó

#### Scenario: Hết Break
- **WHEN** không có Break nào trước dòng hiện tại và người dùng chạy Previous Break
- **THEN** dòng hiện tại không đổi và status bar ghi "No Break before this line"

#### Scenario: Static Log Space
- **WHEN** tab đang xem là một Static Log Space và người dùng mở Command Palette rồi gõ "break"
- **THEN** danh sách không có "Navigate: Next Break" hay "Navigate: Previous Break"

#### Scenario: Phím r
- **WHEN** bàn phím ở Main View của một Live Log Space có Break phía trên dòng 5 000, dòng hiện tại là 1 200, và người dùng nhấn `r`
- **THEN** dòng hiện tại là 5 000

## ADDED Requirements

### Requirement: Nhảy giữa các Warning
Hệ thống SHALL có hai Command "Navigate: Next Warning" và "Navigate: Previous Warning", có trong Command Palette và trang Keymap, với Shortcut mặc định `w` (Next) và `⇧W` (Previous), chỉ chạy khi bàn phím ở Main View hoặc Bottom View. Next Warning SHALL đặt dòng hiện tại vào dòng có LEVEL WARN gần nhất phía sau dòng hiện tại, giống cách Next Error tìm dòng ERROR; Previous Warning làm điều tương tự về phía trước. Khi chưa có dòng hiện tại, Next SHALL tìm từ dòng đầu và Previous từ dòng cuối. Khi không còn Warning theo hướng đó, dòng hiện tại SHALL NOT đổi, status bar SHALL báo "No warning after this line" hoặc "No warning before this line", và lệnh SHALL NOT quay vòng. Bấm số Warning trên status bar SHALL chạy Next Warning.

#### Scenario: Next Warning
- **WHEN** dòng hiện tại là 100, dòng 180 có LEVEL WARN, và người dùng nhấn `w` trong Main View
- **THEN** dòng hiện tại là 180 và dòng 180 nằm trong tầm nhìn

#### Scenario: Previous Warning
- **WHEN** dòng hiện tại là 180, dòng 120 có LEVEL WARN và không có dòng WARN nào giữa 120 và 180, và người dùng nhấn `⇧W`
- **THEN** dòng hiện tại là 120

#### Scenario: Hết Warning
- **WHEN** không có dòng WARN nào sau dòng hiện tại và người dùng chạy Next Warning
- **THEN** dòng hiện tại không đổi và status bar ghi "No warning after this line"
