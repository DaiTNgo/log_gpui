# view-navigation Specification

## Purpose
TBD - created by archiving change main-view-navigation. Update Purpose after archive.
## Requirements
### Requirement: Nhảy giữa các Bookmark
Hệ thống SHALL có hai Command "Navigate: Next Bookmark" và "Navigate: Previous Bookmark", có trong Command Palette và trang Keymap, không gán sẵn Shortcut. Next Bookmark SHALL đặt dòng hiện tại vào dòng đầu của đoạn dòng liền nhau có thanh Bookmark ở Gutter, gần nhất phía sau dòng hiện tại; Previous Bookmark làm điều tương tự về phía trước. Khi chưa có dòng hiện tại, Next SHALL tìm từ dòng đầu và Previous từ dòng cuối. Dòng của mọi danh sách Bookmarks của Log Space SHALL được tính. Dòng tìm được SHALL được đưa vào tầm nhìn của Main View. Khi không còn Bookmark theo hướng đó, dòng hiện tại SHALL NOT đổi, status bar SHALL báo, và lệnh SHALL NOT quay vòng.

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

### Requirement: Nhảy giữa các Break
Hệ thống SHALL có hai Command "Navigate: Next Break" và "Navigate: Previous Break", có trong Command Palette và trang Keymap, không gán sẵn Shortcut. Next Break SHALL đặt dòng hiện tại vào dòng ngay sau Break gần nhất phía sau dòng hiện tại, và SHALL đưa dòng đó vào tầm nhìn sao cho Break phía trên nó cũng thấy được; Previous Break làm điều tương tự về phía trước. Khi không còn Break theo hướng đó, dòng hiện tại SHALL NOT đổi, status bar SHALL báo, và lệnh SHALL NOT quay vòng. Hai Command này SHALL chỉ có trong Command Palette khi tab đang xem là Live Log Space.

#### Scenario: Next Break
- **WHEN** Live Log Space có Break "rotated" phía trên dòng 5 000, dòng hiện tại là 1 200, và người dùng chạy Next Break
- **THEN** dòng hiện tại là 5 000, và Break "rotated" nằm trong tầm nhìn ngay phía trên nó

#### Scenario: Hết Break
- **WHEN** không có Break nào trước dòng hiện tại và người dùng chạy Previous Break
- **THEN** dòng hiện tại không đổi và status bar ghi "No Break before this line"

#### Scenario: Static Log Space
- **WHEN** tab đang xem là một Static Log Space và người dùng mở Command Palette rồi gõ "break"
- **THEN** danh sách không có "Navigate: Next Break" hay "Navigate: Previous Break"

### Requirement: Click trong Main View đặt dòng hiện tại
Click vào bất kỳ đâu trên một hàng của Main View, ở Gutter hay ở một ô, SHALL đặt hàng đó làm dòng hiện tại. Dòng hiện tại của Bottom View SHALL đi theo khi dòng đó có trong Focus Tab đang mở, và Inspector SHALL hiện dòng đó. Bắt đầu bôi chọn text trong một ô SHALL cũng đặt dòng hiện tại vào hàng nơi bắt đầu bôi.

#### Scenario: Click vào ô MESSAGE
- **WHEN** người dùng click vào text trong ô MESSAGE của dòng 312
- **THEN** dòng 312 là dòng hiện tại, và Inspector hiện toàn bộ text lưu của dòng 312

#### Scenario: Bottom View đi theo
- **WHEN** Focus Tab đang mở có liệt kê dòng 312 và người dùng click dòng 312 trong Main View
- **THEN** dòng 312 cũng là dòng hiện tại của Bottom View và được cuộn vào tầm nhìn ở đó

#### Scenario: Dòng không có trong Bottom View
- **WHEN** Focus Tab đang mở không liệt kê dòng 313 và người dùng click dòng 313 trong Main View
- **THEN** dòng 313 là dòng hiện tại của Main View, và danh sách của Bottom View không đổi

### Requirement: Static Log Space lần đầu mở ở đầu
Một Static Log Space được mở lần đầu SHALL hiện dòng đầu tiên ở trên cùng của Main View, và SHALL NOT có dòng hiện tại cho tới khi người dùng click, Search, Go to time hay chạy một lệnh nhảy. Lần mở sau của cùng Log Space SHALL về vị trí đã nhớ. Static Log Space SHALL NOT có Follow, kể cả khi file của nó được ghi thêm.

#### Scenario: Mở file mới
- **WHEN** người dùng mở `api.log` thành một Static Log Space mới
- **THEN** dòng 1 ở trên cùng của Main View

#### Scenario: Mở lại
- **WHEN** người dùng đã cuộn "Checkout" tới dòng 8 000, chuyển sang tab khác rồi quay lại
- **THEN** Main View của "Checkout" vẫn ở dòng 8 000

#### Scenario: File static được ghi thêm
- **WHEN** `api.log` của một Static Log Space được ghi thêm 50 dòng trong lúc Main View đang ở dòng 8 000
- **THEN** Main View vẫn ở dòng 8 000, và status bar không có Follow

### Requirement: Continuation Line không gập được
Main View SHALL hiện mỗi Continuation Line thành một hàng riêng và SHALL NOT có cách gập một Parent Line cùng các Continuation Line của nó thành một hàng.

#### Scenario: Stack trace
- **WHEN** một dòng ERROR có 30 Continuation Line phía sau
- **THEN** Main View hiện 31 hàng, không có nút gập, và Inspector hiện cả 31 dòng khi dòng ERROR là dòng hiện tại

