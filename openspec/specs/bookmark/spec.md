# bookmark Specification

## Purpose
Bookmark: gom các dòng log chứng minh một lỗi thành từng đoạn có ghi chú, theo thứ tự người dùng sắp, để đọc lại và gửi đi (ADR-0020). Chọn dòng ở Gutter tách khỏi chọn text; tạo và sửa Bookmark với ít thao tác nhất, không hộp xác nhận.
## Requirements
### Requirement: Chọn dòng ở Gutter
Bấm vào Gutter của một dòng, trong view hay Bottom View, SHALL chọn trọn dòng đó (Line Selection) và bỏ chọn các dòng khác. Shift-bấm SHALL chọn từ dòng đã chọn đầu tiên tới dòng được bấm. ⌘-bấm SHALL thêm hoặc bỏ một dòng. Kéo dọc trên Gutter SHALL chọn các dòng đi qua. Chọn một dòng SHALL chọn kèm Continuation Line của nó. Dòng đang chọn SHALL có nền riêng. Line Selection SHALL NOT tự mở gì, và SHALL tách khỏi vùng chọn text trong ô.

#### Scenario: Chọn một khoảng
- **WHEN** người dùng bấm Gutter dòng 9 rồi Shift-bấm Gutter dòng 11
- **THEN** dòng 9, 10, 11 được chọn và không có menu hay thanh nào hiện

#### Scenario: Chọn rời
- **WHEN** dòng 9 đang chọn và người dùng ⌘-bấm Gutter dòng 15
- **THEN** dòng 9 và 15 cùng được chọn

### Requirement: Tạo Bookmark
`B`, khi không ô nhập nào giữ con trỏ, SHALL tạo Bookmark từ Line Selection. Rê chuột lên một dòng chưa thuộc Bookmark nào SHALL hiện nút `+` trong Gutter; bấm `+` SHALL tạo Bookmark từ Line Selection nếu dòng đó đang được chọn, ngược lại từ riêng dòng đó. Các dòng liền nhau SHALL vào cùng một Bookmark; các dòng rời nhau SHALL tạo mỗi nhóm liền nhau một Bookmark. Bookmark mới SHALL có ghi chú trống, trừ khi tạo từ Focus Tab. Dòng thuộc một Bookmark SHALL có vạch ở Gutter, trong view lẫn Bottom View.

Sau khi tạo, Line Selection SHALL được bỏ, Bookmarks Tab SHALL có chấm báo khi đang không mở, và status bar SHALL hiện "Bookmarked" kèm "Undo ⌘Z" một lúc.

#### Scenario: Tạo bằng phím
- **WHEN** dòng 9 tới 11 đang chọn ở Gutter và người dùng nhấn `B`
- **THEN** một Bookmark chứa dòng 9 tới 11 được tạo, ba dòng có vạch ở Gutter, và status bar hiện "Bookmarked  Undo ⌘Z"

#### Scenario: Tạo bằng nút +
- **WHEN** không có dòng nào đang chọn và người dùng rê chuột lên dòng 40 rồi bấm `+` ở Gutter
- **THEN** một Bookmark chỉ chứa dòng 40 và các Continuation Line của nó được tạo

### Requirement: Bookmarks Tab
Bottom View SHALL có Bookmarks Tab cạnh các Focus Tab, Terminal và Inspector. Mỗi lúc Bottom View SHALL hiện một tab, cộng thêm nhiều nhất một phần ở Left hoặc Right. Bookmarks Tab SHALL liệt kê các Bookmark của Log Space thành thẻ, mỗi thẻ có số thứ tự, ô ghi chú gõ được, Source File và khoảng dòng, giờ của dòng đầu, nút bỏ Bookmark, và các dòng của nó đúng như lưu trữ. Bấm một dòng trong thẻ SHALL cuộn view tới dòng đó và Inspector hiện dòng đó; thẻ SHALL NOT có nút nhảy riêng. Kéo thẻ SHALL đổi thứ tự. "Copy as Markdown" và "Export…" SHALL chỉ hiện khi Bookmarks Tab đang mở. Bookmarks Tab SHALL NOT hiện số đếm dòng.

#### Scenario: Một tab mỗi lúc
- **WHEN** Focus Tab đang mở và người dùng bấm Bookmarks Tab
- **THEN** Bottom View chỉ hiện các thẻ Bookmark, nội dung Focus Tab ẩn đi

#### Scenario: Nhảy về dòng gốc
- **WHEN** người dùng bấm dòng thứ hai trong thẻ Bookmark 2
- **THEN** view cuộn tới dòng đó và Inspector hiện dòng đó

#### Scenario: Tab trống
- **WHEN** Log Space chưa có Bookmark và người dùng mở Bookmarks Tab
- **THEN** tab hiện câu hướng dẫn rê chuột lên dòng rồi bấm `+`, hoặc chọn dòng ở Gutter rồi nhấn `B`

#### Scenario: Bookmarks bên trái
- **WHEN** người dùng đưa Bookmarks sang Left trong lúc Focus Tab đang mở
- **THEN** các thẻ Bookmark ở nửa trái của Bottom View và Focus Tab ở nửa phải

### Requirement: Thêm dòng vào Bookmark có sẵn
Mỗi thẻ SHALL có nút "+ Add lines". Bấm nút SHALL đặt Bookmark đó làm Target Bookmark: thẻ có viền nổi bật, và một dải "Adding to <số> · <ghi chú>" kèm nút Done hiện dưới ô Search và ở đầu Bottom View. Khi có Target Bookmark, `B` và nút `+` ở Gutter SHALL thêm dòng vào Target Bookmark thay vì tạo Bookmark mới, và tooltip của `+` SHALL ghi "Add to bookmark <số>". Done, Esc hay bấm lại nút trên thẻ SHALL bỏ Target Bookmark. `⇧B` SHALL thêm Line Selection vào Bookmark dùng gần nhất mà không cần Target Bookmark.

Dòng thêm vào SHALL nằm theo thứ tự dòng trong Bookmark. Giữa hai dòng không liền nhau của cùng một file, thẻ SHALL hiện một hàng "⋯"; bấm hàng đó SHALL hiện các dòng ở giữa bằng chữ mờ, không thêm chúng vào Bookmark.

#### Scenario: Thêm bằng Target Bookmark
- **WHEN** người dùng bấm "+ Add lines" trên Bookmark 2, rồi bấm `+` ở Gutter dòng 30
- **THEN** dòng 30 vào Bookmark 2, không có Bookmark mới, và dải "Adding to 2" vẫn hiện

#### Scenario: Kết thúc
- **WHEN** đang có Target Bookmark và người dùng nhấn Esc
- **THEN** dải biến mất và `B` lại tạo Bookmark mới

#### Scenario: Dòng không liền nhau
- **WHEN** Bookmark có dòng 403 và 407 của `api.log`
- **THEN** thẻ hiện dòng 403, một hàng "⋯", rồi dòng 407; bấm "⋯" hiện dòng 404 tới 406 bằng chữ mờ

### Requirement: Sửa dòng ngay trên thẻ
Rê chuột lên thẻ SHALL hiện "↑ More above" ở đầu và "↓ More below" ở cuối; bấm SHALL thêm dòng liền trước dòng đầu, hoặc liền sau dòng cuối, của cùng file, kèm Continuation Line của nó. Rê chuột lên một dòng của thẻ có từ hai dòng trở lên SHALL hiện nút × để bỏ riêng dòng đó.

#### Scenario: Thêm dòng phía trên
- **WHEN** Bookmark bắt đầu ở dòng 403 của `api.log` và người dùng bấm "↑ More above"
- **THEN** dòng 402 của `api.log` vào Bookmark

#### Scenario: Bỏ một dòng
- **WHEN** người dùng bấm × trên dòng 405 của một Bookmark có dòng 403 tới 406
- **THEN** Bookmark còn dòng 403, 404 và 406, với một hàng "⋯" giữa 404 và 406

### Requirement: Bookmark từ Bottom View
Dòng trong Focus Tab SHALL có Gutter như view: chọn dòng, nút `+`, `B`, Line Menu và vạch Bookmark. Bookmark tạo từ một Focus Tab SHALL có ghi chú điền sẵn gồm, theo thứ tự và cách nhau bằng " · ": Search Expression của Log Space; text Focus Find của tab khi Find Filter của tab đang bật; tóm tắt Filter đang bật (ví dụ "timeout && payment · ERROR, WARN"). Phần nào rỗng SHALL bị bỏ cùng dấu ngăn của nó; người dùng sửa được ghi chú. Chuột phải lên một Focus Tab SHALL có "Bookmark all lines", tạo một Bookmark chứa mọi dòng tab đó đang liệt kê.

#### Scenario: Ghi chú điền sẵn
- **WHEN** Search của Log Space là `payment`, Filter LEVEL là ERROR và WARN, Find Filter của tab tắt, và người dùng bấm `+` ở Gutter một dòng của tab
- **THEN** Bookmark mới có ghi chú "payment · ERROR, WARN"

#### Scenario: Ghi chú có Focus Find
- **WHEN** Search là `payment`, tab có Focus Find `user=42` với Find Filter bật, không có Filter, và người dùng bấm `+` ở Gutter một dòng của tab
- **THEN** Bookmark mới có ghi chú "payment · user=42"

#### Scenario: Bookmark all lines
- **WHEN** Focus Tab liệt kê dòng 12, 40 và 41, người dùng chuột phải lên tab và chọn "Bookmark all lines"
- **THEN** một Bookmark chứa dòng 12, 40, 41 được tạo, với một hàng "⋯" giữa 12 và 40

### Requirement: Undo thay cho xác nhận
Tạo, thêm dòng, bỏ dòng, bỏ Bookmark SHALL NOT hỏi xác nhận. Status bar SHALL hiện ngay thông báo kèm "Undo ⌘Z" một lúc, và ⌘Z SHALL đưa Bookmark về như trước thao tác đó.

#### Scenario: Bỏ nhầm
- **WHEN** người dùng bấm × trên thẻ Bookmark 1 rồi nhấn ⌘Z
- **THEN** Bookmark 1 trở lại với đủ dòng và ghi chú

### Requirement: Bookmark giữ dòng, không giữ bản sao
Bookmark SHALL giữ dòng theo file, Generation và số dòng, như Marker. Bookmark SHALL thuộc về Log Space (hoặc File View) nó được tạo trên, và SHALL được lưu cùng Log Space đó khi đóng tab và khi khởi động lại. Bookmark của Live Log Space SHALL NOT được giữ qua lần khởi động, vì dòng của nó rời khỏi Live Window. Remove Log Space SHALL bỏ các Bookmark của nó, và Undo SHALL đưa chúng lại. Dòng rời khỏi Live Window SHALL ở lại trong Bookmark như một dòng không còn được giữ: thẻ SHALL vẽ số dòng của nó và chữ "no longer held" thay cho text, hàng đó SHALL NOT bấm được để tới dòng, và Copy, Copy as Markdown và phần Markdown của Export SHALL bỏ qua nó; ảnh của Export SHALL vẽ nó như thẻ vẽ (xem bookmark-export-report). Bookmark mà mọi dòng đều không còn được giữ SHALL ở lại với ghi chú của nó cho tới khi người dùng bỏ. Dòng của một file bị bỏ khỏi Log Space SHALL rời khỏi Bookmark; Bookmark không còn dòng nào vì lý do đó SHALL biến mất.

#### Scenario: Khởi động lại
- **WHEN** Static Log Space có ba Bookmark, người dùng thoát rồi mở lại ứng dụng
- **THEN** ba Bookmark vẫn còn với đúng dòng, thứ tự và ghi chú

#### Scenario: Đóng tab rồi mở lại
- **WHEN** "Payment" có Bookmark 1, người dùng đóng tab "Payment" rồi bấm "Payment" trên sidebar
- **THEN** Bookmark 1 vẫn còn với đúng dòng và ghi chú

#### Scenario: Remove rồi Undo
- **WHEN** người dùng Remove "Payment" có Bookmark 1 rồi nhấn ⌘Z
- **THEN** "Payment" quay lại cùng Bookmark 1

#### Scenario: Bookmark từ bản cũ
- **WHEN** `bookmarks.tsv` của bản trước có một Bookmark trên `api.log` và `worker.log`, và sau khi nâng cấp có Static Log Space "payments" chứa đúng hai file đó
- **THEN** Bookmark đó thuộc "payments", và `bookmarks.tsv` không còn được đọc lần sau

#### Scenario: Dòng rời Live Window
- **WHEN** một Bookmark của Live Log Space giữ dòng 240 và 260, và dòng 240 rời Live Window
- **THEN** thẻ vẫn có hai hàng, hàng của dòng 240 ghi "no longer held", hàng của dòng 260 vẫn có text

#### Scenario: Chép bỏ qua dòng không còn
- **WHEN** người dùng chọn "Copy as Markdown" trên danh sách có Bookmark đó
- **THEN** clipboard có ghi chú và text của dòng 260, không có dòng nào cho dòng 240

#### Scenario: Export có dòng không còn trong ảnh, không trong Markdown
- **WHEN** người dùng Export danh sách có Bookmark đó
- **THEN** file Markdown có text của dòng 260 và không có dòng cho dòng 240, còn ảnh có hàng "no longer held" của dòng 240

#### Scenario: Mọi dòng đã rời
- **WHEN** cả dòng 240 và 260 đã rời Live Window
- **THEN** thẻ vẫn còn với ghi chú và hai hàng "no longer held"

#### Scenario: Bỏ file khỏi Log Space
- **WHEN** một Bookmark chỉ giữ dòng của `worker.log` và người dùng bỏ `worker.log` khỏi Log Space
- **THEN** Bookmark đó biến mất

