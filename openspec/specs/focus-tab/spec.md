# focus-tab Specification

## Purpose
TBD - created by archiving change focus-tab-details. Update Purpose after archive.
## Requirements
### Requirement: Dấu Find Filter trên tên tab
Tên của một Focus Tab SHALL kèm một dấu phễu khi Find Filter của tab đó đang bật và ô Focus Find của nó khác rỗng. Tab không thoả cả hai điều kiện SHALL NOT có dấu.

#### Scenario: Tab đang bị thu hẹp
- **WHEN** nhóm có "Focus 1" và "Focus 2", và "Focus 1" có Find `user=42` với Find Filter bật
- **THEN** tên "Focus 1" có dấu phễu, tên "Focus 2" không có

#### Scenario: Phễu bật nhưng Find rỗng
- **WHEN** Find Filter của một tab bật và ô Find của nó rỗng
- **THEN** tên tab không có dấu phễu

### Requirement: Đóng Focus Tab
Khi nhóm có từ hai Focus Tab, rê chuột lên một tab SHALL hiện nút × để đóng tab đó, và menu chuột phải của tab SHALL có "Close tab". Khi nhóm chỉ có một Focus Tab, tab đó SHALL NOT đóng được. Hệ thống SHALL NOT gán Shortcut mặc định cho việc đóng Focus Tab; ⌘W SHALL tiếp tục đóng tab Log Space.

#### Scenario: Đóng bằng ×
- **WHEN** nhóm có hai Focus Tab và người dùng bấm × trên "Focus 2"
- **THEN** "Focus 2" đóng và tab còn lại tên là "Focus"

#### Scenario: Một tab
- **WHEN** nhóm chỉ có một Focus Tab và người dùng rê chuột lên nó
- **THEN** không có nút ×

#### Scenario: ⌘W
- **WHEN** con trỏ đang ở Bottom View và người dùng nhấn ⌘W
- **THEN** tab Log Space đóng, theo nghĩa hiện có của ⌘W

### Requirement: ⌘F vào ô Focus Find
Hệ thống SHALL có Command "Focus Find: Focus the Find Field" đưa con trỏ vào ô Focus Find của Focus Tab đang mở. Khi con trỏ bàn phím ở trong Bottom View, ⌘F SHALL chạy Command này; ở mọi chỗ khác ⌘F SHALL chạy "Search: Find in Log" như hiện có. Khi con trỏ đã ở ô Focus Find, ⌘F SHALL chọn hết nội dung ô.

#### Scenario: Con trỏ ở Bottom View
- **WHEN** người dùng vừa bấm một hàng của Focus Tab rồi nhấn ⌘F
- **THEN** con trỏ vào ô Focus Find

#### Scenario: Con trỏ ở Main View
- **WHEN** người dùng vừa bấm một dòng của Main View rồi nhấn ⌘F
- **THEN** con trỏ vào ô Search

### Requirement: Thanh Find chỉ chứa thứ của Find
Thanh Find của Focus Tab SHALL gồm: icon history, ô Find, công tắc Regex, phễu Find Filter, chỗ ghi số, và nút tới chỗ trước / kế tiếp. Thanh Find SHALL NOT có công tắc Search Highlight; công tắc đó SHALL chỉ đổi được ở Settings.

#### Scenario: Không có bút
- **WHEN** người dùng mở một Focus Tab
- **THEN** thanh Find không có nút bút Search Highlight

#### Scenario: Đổi ở Settings
- **WHEN** người dùng tắt Search Highlight ở Settings › Log view
- **THEN** Match của Search không còn được tô trong Bottom View

### Requirement: Số dòng của Focus Tab
Thanh Find SHALL luôn ghi một con số: khi ô Find rỗng, số dòng tab đang liệt kê ("1 204 lines", "1 line"); khi có Find và Find Filter tắt, vị trí trên tổng số chỗ tìm thấy ("3 of 41"); khi có Find và Find Filter bật, số dòng còn lại trên số dòng trước khi Find thu hẹp ("41 of 1 204 lines").

#### Scenario: Find rỗng
- **WHEN** tab liệt kê 1 204 dòng và ô Find rỗng
- **THEN** thanh Find ghi "1 204 lines"

#### Scenario: Đang Find
- **WHEN** Find `timeout` tìm thấy 41 chỗ, Find Filter tắt, và người dùng đang ở chỗ thứ 3
- **THEN** thanh Find ghi "3 of 41"

#### Scenario: Find Filter bật
- **WHEN** 1 204 dòng qua Filter và Search, và Find Filter chỉ giữ lại 41 dòng
- **THEN** thanh Find ghi "41 of 1 204 lines"

### Requirement: Focus Tab bám dòng mới ở Live
Trong một Live Log Space, khi có dòng mới vào danh sách của một Focus Tab: nếu danh sách đang cuộn tới cuối thì nó SHALL cuộn để dòng mới nhất nằm trong tầm nhìn; nếu người dùng đã cuộn lên thì vị trí cuộn SHALL giữ nguyên. Việc này SHALL NOT phụ thuộc vào Follow của Main View và SHALL NOT đổi dòng hiện tại.

#### Scenario: Đang ở cuối
- **WHEN** Focus Tab đang cuộn tới cuối và một dòng mới qua được Filter và Search
- **THEN** dòng mới hiện ở cuối danh sách, trong tầm nhìn

#### Scenario: Đã cuộn lên
- **WHEN** người dùng đã cuộn Focus Tab lên giữa danh sách và có dòng mới
- **THEN** các hàng đang thấy không dịch chuyển, và số dòng ở thanh Find tăng

#### Scenario: Main View không Follow
- **WHEN** Main View đã cuộn lên (không Follow), Focus Tab đang ở cuối, và có dòng mới
- **THEN** Focus Tab vẫn bám dòng mới, Main View đứng yên

### Requirement: Trạng thái rỗng của Focus Tab
Khi Focus Tab không liệt kê dòng nào, nó SHALL ghi đúng một trong ba câu: "Search above or add a Filter to list lines here" khi Search rỗng và Filter không có điều kiện; "No line passes the Filter and Search" khi có điều kiện mà không dòng nào qua; "Find matches none of the N lines" kèm nút "Turn off Find Filter" khi có dòng qua Filter và Search nhưng Find Filter bỏ hết.

#### Scenario: Chưa có điều kiện
- **WHEN** Search rỗng, Filter không có điều kiện, và người dùng mở Bottom View
- **THEN** Focus Tab ghi "Search above or add a Filter to list lines here"

#### Scenario: Không dòng nào qua
- **WHEN** Search là `zzzz` và không dòng nào có nó
- **THEN** Focus Tab ghi "No line passes the Filter and Search"

#### Scenario: Find Filter bỏ hết
- **WHEN** 1 204 dòng qua Filter và Search, Find là `zzzz` với Find Filter bật
- **THEN** Focus Tab ghi "Find matches none of the 1 204 lines" và có nút "Turn off Find Filter"

#### Scenario: Tắt phễu từ trạng thái rỗng
- **WHEN** người dùng bấm "Turn off Find Filter"
- **THEN** Find Filter của tab tắt và tab liệt kê lại 1 204 dòng

### Requirement: Hành động trên cả Focus Tab
Khung của nhóm Focus trong hàng tab SHALL có nút + tạo Focus Tab mới và nút Copy chép mọi dòng Focus Tab đang mở liệt kê, sau tab cuối của nhóm. Menu chuột phải của tab SHALL có "Duplicate tab", "Close tab", "Bookmark all lines", "Export lines…" và các mục chỗ đặt. Focus Tab SHALL NOT có nút ⋯ và SHALL NOT có "Open in new tab".

#### Scenario: Export từ menu của tab
- **WHEN** người dùng chuột phải tên một Focus Tab và chọn "Export lines…"
- **THEN** hộp lưu file mở ra, và file lưu chứa các dòng tab đang liệt kê, đúng như lưu trữ

#### Scenario: Không còn Open in new tab
- **WHEN** người dùng mở mọi menu của một Focus Tab
- **THEN** không menu nào có "Open in new tab", và khung nhóm Focus không có nút ⋯

