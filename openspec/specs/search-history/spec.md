# search-history Specification

## Purpose
TBD - created by archiving change search-and-find-history. Update Purpose after archive.
## Requirements
### Requirement: Hai history của cả app
Hệ thống SHALL giữ hai Search History: một cho ô Search ở view bar và một cho ô Focus Find ở Bottom View. Mỗi history SHALL dùng chung cho mọi Log Space và mọi Focus Tab, và SHALL được giữ qua lần mở lại app. Mục của history này SHALL NOT xuất hiện trong history kia.

#### Scenario: Dùng chung giữa các Log Space
- **WHEN** người dùng tìm `timeout` ở Log Space "Payment" rồi mở history của ô Search ở Log Space "Auth"
- **THEN** danh sách có `timeout`

#### Scenario: Giữ qua lần mở lại
- **WHEN** history của ô Search có `timeout`, người dùng thoát app rồi mở lại
- **THEN** history của ô Search vẫn có `timeout`, dù ô Search đang rỗng

#### Scenario: Hai danh sách riêng
- **WHEN** người dùng tìm `timeout` ở ô Search và `user=42` ở ô Focus Find
- **THEN** history của ô Search có `timeout` và không có `user=42`, history của ô Focus Find có `user=42` và không có `timeout`

### Requirement: Ghi một mục vào history
Một mục SHALL được ghi khi người dùng nhấn Enter hoặc ⇧Enter trong ô, hoặc khi ô mất con trỏ, với điều kiện nội dung sau khi bỏ khoảng trắng hai đầu khác rỗng và là biểu thức hợp lệ. Mục SHALL giữ text và trạng thái công tắc Regex của ô lúc đó. Hệ thống SHALL NOT ghi mục theo từng phím gõ. Biểu thức sai cú pháp hay regex không hợp lệ SHALL NOT được ghi.

#### Scenario: Enter
- **WHEN** người dùng gõ `timeout && payment` vào ô Search và nhấn Enter
- **THEN** history của ô Search có `timeout && payment` ở đầu

#### Scenario: Rời ô
- **WHEN** người dùng gõ `refused` vào ô Search rồi bấm vào một dòng của Main View
- **THEN** history của ô Search có `refused` ở đầu

#### Scenario: Đang gõ
- **WHEN** người dùng gõ `t`, `ti`, `tim` vào ô Search mà chưa nhấn Enter và chưa rời ô
- **THEN** history không có `t`, `ti` hay `tim`

#### Scenario: Biểu thức sai
- **WHEN** người dùng gõ `timeout &&` rồi nhấn Enter
- **THEN** history không có `timeout &&`

#### Scenario: Giữ Regex
- **WHEN** công tắc Regex đang bật, người dùng gõ `time(out|d)` rồi nhấn Enter
- **THEN** history có mục `time(out|d)` được đánh dấu là regex

### Requirement: Hai mươi mục, không trùng
Mỗi history SHALL giữ nhiều nhất 20 mục, mới nhất ở đầu. Hai mục SHALL là một khi cùng text và cùng trạng thái Regex; ghi lại một mục đã có SHALL đưa nó lên đầu thay vì thêm mục mới. Khi vượt 20, mục cũ nhất SHALL bị bỏ.

#### Scenario: Dùng lại
- **WHEN** history là `refused`, `timeout` (mới nhất trước) và người dùng tìm lại `timeout`
- **THEN** history là `timeout`, `refused`, không có hai `timeout`

#### Scenario: Cùng text khác Regex
- **WHEN** history có `timeout` không regex và người dùng tìm `timeout` với Regex bật
- **THEN** history có hai mục `timeout`, một mục được đánh dấu là regex

#### Scenario: Mục thứ 21
- **WHEN** history đã có 20 mục và người dùng tìm một điều kiện mới
- **THEN** history có 20 mục, điều kiện mới ở đầu, và mục cũ nhất không còn

### Requirement: Mở history bằng icon
Ô Search và ô Focus Find SHALL mỗi ô có một icon history. Bấm icon SHALL mở danh sách history của ô đó ngay dưới ô, mục mới nhất ở trên, mục regex kèm dấu `.*`. Danh sách SHALL NOT tự mở khi ô nhận con trỏ hay khi người dùng gõ. Khi danh sách đang mở, ↑ ↓ SHALL đi giữa các mục, Enter SHALL dùng mục đang chọn, Esc hay bấm ra ngoài SHALL đóng danh sách. Khi danh sách đóng, ↑ ↓ và Enter trong ô SHALL giữ nghĩa hiện có. Khi history rỗng, danh sách SHALL ghi "No history yet". Mỗi ô SHALL có một lệnh trong Keymap để mở history của nó, không gán sẵn Shortcut.

#### Scenario: Mở danh sách
- **WHEN** người dùng bấm icon history trong ô Search
- **THEN** danh sách history của ô Search mở dưới ô, mới nhất ở trên

#### Scenario: Bấm vào ô không mở
- **WHEN** người dùng bấm vào ô Search đang rỗng
- **THEN** con trỏ vào ô và danh sách history không mở

#### Scenario: Phím mũi tên khi danh sách đóng
- **WHEN** danh sách history đang đóng, ô Search có `timeout`, và người dùng nhấn ↓ trong ô
- **THEN** view tới Match kế tiếp, và danh sách history không mở

#### Scenario: History rỗng
- **WHEN** chưa có mục nào và người dùng bấm icon history
- **THEN** danh sách ghi "No history yet"

### Requirement: Dùng lại một mục
Bấm một mục của danh sách, hoặc nhấn Enter khi mục đó đang được chọn, SHALL đưa text của mục vào ô, đặt công tắc Regex của ô theo mục, chạy điều kiện ngay, đóng danh sách, để con trỏ trong ô, và đưa mục đó lên đầu history. Dùng một mục của history Focus Find SHALL NOT đổi Find Filter của Focus Tab.

#### Scenario: Dùng một mục của Search
- **WHEN** ô Search rỗng với Regex tắt, và người dùng mở history rồi bấm mục regex `time(out|d)`
- **THEN** ô Search ghi `time(out|d)`, công tắc Regex bật, Match được tính lại, và danh sách đóng

#### Scenario: Dùng một mục của Focus Find
- **WHEN** Find Filter của tab đang bật và người dùng bấm mục `user=42` trong history của Focus Find
- **THEN** ô Focus Find ghi `user=42`, Find Filter vẫn bật, và tab chỉ liệt kê các dòng có `user=42`

### Requirement: Xoá history
Mỗi mục của danh sách SHALL có nút ×, hiện khi rê chuột lên mục; bấm SHALL xoá mục đó và giữ danh sách mở. Cuối danh sách SHALL có "Clear history", xoá mọi mục của history của ô đó và SHALL NOT xoá history của ô kia. Hai thao tác SHALL NOT hỏi xác nhận.

#### Scenario: Xoá một mục
- **WHEN** history là `timeout`, `refused` và người dùng bấm × ở `refused`
- **THEN** history chỉ còn `timeout`, và danh sách vẫn mở

#### Scenario: Clear history
- **WHEN** người dùng bấm "Clear history" trong danh sách của ô Search
- **THEN** history của ô Search rỗng, và history của ô Focus Find không đổi

