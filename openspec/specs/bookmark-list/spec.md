# bookmark-list Specification

## Purpose
TBD - created by archiving change bookmark-lists-and-cards. Update Purpose after archive.
## Requirements
### Requirement: Tên của danh sách Bookmarks
Mỗi danh sách Bookmarks SHALL có một tên hiện trên tab của nó. Khi chưa đặt, tên SHALL là "Bookmarks" cho danh sách đầu tiên và "Bookmarks N" cho các danh sách sau. Double click tên tab, hoặc chọn "Rename…" trong menu chuột phải của tab, SHALL cho sửa tên tại chỗ: Enter SHALL nhận, Esc SHALL huỷ, và tên rỗng SHALL đưa về tên mặc định. Tên SHALL được lưu cùng danh sách và SHALL NOT cần duy nhất.

#### Scenario: Đổi tên
- **WHEN** người dùng double click tab "Bookmarks 2", gõ `db timeout` rồi nhấn Enter
- **THEN** tab ghi "db timeout"

#### Scenario: Huỷ
- **WHEN** người dùng đang sửa tên, gõ `abc` rồi nhấn Esc
- **THEN** tên tab như trước khi sửa

#### Scenario: Tên rỗng
- **WHEN** người dùng xoá hết tên của danh sách thứ hai rồi nhấn Enter
- **THEN** tab ghi "Bookmarks 2"

#### Scenario: Giữ qua lần mở lại
- **WHEN** một Static Log Space có danh sách tên "db timeout", người dùng thoát app rồi mở lại
- **THEN** danh sách vẫn tên "db timeout"

### Requirement: Chuyển Bookmark sang danh sách khác
Khi Log Space có từ hai danh sách Bookmarks, menu chuột phải của một thẻ Bookmark SHALL có "Move to" với menu con liệt kê các danh sách khác theo tên. Chọn một danh sách SHALL chuyển Bookmark xuống cuối danh sách đó, giữ nguyên dòng và ghi chú. Undo SHALL đưa Bookmark về danh sách và vị trí cũ. Khi chỉ có một danh sách, menu SHALL NOT có "Move to".

#### Scenario: Chuyển
- **WHEN** Bookmark 1 ở danh sách "Bookmarks" và người dùng chuột phải thẻ, chọn "Move to" rồi "db timeout"
- **THEN** Bookmark đó là thẻ cuối của "db timeout" với đúng dòng và ghi chú, và không còn trong "Bookmarks"

#### Scenario: Undo
- **WHEN** người dùng vừa chuyển một Bookmark rồi nhấn ⌘Z
- **THEN** Bookmark trở lại danh sách và vị trí cũ

#### Scenario: Một danh sách
- **WHEN** Log Space chỉ có một danh sách và người dùng chuột phải một thẻ
- **THEN** menu không có "Move to"

### Requirement: Đóng danh sách Bookmarks
"Close list" SHALL đóng danh sách của tab. Khi danh sách còn Bookmark, các Bookmark SHALL được chuyển xuống cuối danh sách đầu tiên còn lại, giữ thứ tự, và status bar SHALL báo số Bookmark đã chuyển và tên danh sách nhận. Đóng danh sách SHALL NOT xoá Bookmark nào và SHALL NOT hỏi xác nhận. Undo SHALL mở lại danh sách với tên và các Bookmark của nó. Danh sách duy nhất còn lại SHALL NOT đóng được.

#### Scenario: Danh sách rỗng
- **WHEN** người dùng chọn "Close list" trên một danh sách không có Bookmark
- **THEN** danh sách đóng

#### Scenario: Danh sách còn Bookmark
- **WHEN** "db timeout" có hai Bookmark và người dùng chọn "Close list" trên nó
- **THEN** "db timeout" đóng, hai Bookmark nằm cuối danh sách "Bookmarks", và status bar báo "Moved 2 bookmarks to Bookmarks"

#### Scenario: Undo
- **WHEN** người dùng vừa đóng "db timeout" rồi nhấn ⌘Z
- **THEN** "db timeout" mở lại với hai Bookmark của nó

#### Scenario: Danh sách cuối cùng
- **WHEN** Log Space chỉ có một danh sách
- **THEN** "Close list" bị mờ

### Requirement: Δt của thẻ Bookmark
Dòng phụ của một thẻ Bookmark SHALL ghi, sau giờ của dòng đầu, khoảng thời gian từ timestamp sớm nhất tới timestamp muộn nhất của các dòng trong thẻ, khi thẻ có ít nhất hai dòng có timestamp. Continuation Line SHALL dùng timestamp của Parent Line. Thẻ có ít hơn hai dòng có timestamp SHALL NOT ghi khoảng này.

#### Scenario: Nhiều dòng
- **WHEN** một thẻ giữ dòng lúc 10:00:12.500 và dòng lúc 10:00:14.900
- **THEN** dòng phụ của thẻ kết thúc bằng "· 2.4 s"

#### Scenario: Một dòng
- **WHEN** một thẻ chỉ giữ một dòng
- **THEN** dòng phụ không ghi khoảng thời gian

### Requirement: Dòng trong thẻ là nguyên văn
Mỗi dòng trong thẻ Bookmark SHALL hiện text lưu trữ của dòng, đủ mọi phần, và SHALL NOT thay đổi theo bộ cột đang bật ở Main View và Bottom View.

#### Scenario: Ẩn một cột
- **WHEN** người dùng tắt cột LEVEL ở mục Columns
- **THEN** các dòng trong thẻ Bookmark vẫn có phần level như trong file

### Requirement: Hành động trên cả danh sách
Khung của nhóm Bookmarks trong hàng tab SHALL có nút + tạo danh sách mới và đúng một nút Export (tooltip "Export…") cho danh sách đang mở; nút Export SHALL luôn có mặt, mờ và không làm gì khi danh sách chưa có Bookmark, để khung không đổi chỗ khi danh sách đầy lên hay rỗng đi. Bấm Export SHALL mở ngay hộp thoại lưu của Export; khung SHALL NOT có nút Copy hay nút ⋯ với menu. Danh sách Bookmarks SHALL NOT có "Open in new tab". Menu chuột phải của tab danh sách SHALL có "Rename…", "Close list" và các mục chỗ đặt.

#### Scenario: Chỉ một nút Export
- **WHEN** danh sách đang mở có Bookmark
- **THEN** khung nhóm Bookmarks có nút + và nút Export, không có nút Copy và không có nút ⋯; bấm Export mở hộp thoại lưu

