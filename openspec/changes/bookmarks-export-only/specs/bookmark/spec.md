## MODIFIED Requirements

### Requirement: Bookmarks Tab
Bottom View SHALL có Bookmarks Tab cạnh các Focus Tab, Terminal và Inspector. Mỗi lúc Bottom View SHALL hiện một tab, cộng thêm nhiều nhất một phần ở Left hoặc Right. Bookmarks Tab SHALL liệt kê các Bookmark của Log Space thành thẻ, mỗi thẻ có số thứ tự, ô ghi chú gõ được, Source File và khoảng dòng, giờ của dòng đầu, nút bỏ Bookmark, và các dòng của nó đúng như lưu trữ. Bấm một dòng trong thẻ SHALL cuộn view tới dòng đó và Inspector hiện dòng đó; thẻ SHALL NOT có nút nhảy riêng. Kéo thẻ SHALL đổi thứ tự. Nút Export SHALL chỉ hiện khi Bookmarks Tab đang mở. Bookmarks Tab SHALL NOT hiện số đếm dòng.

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

### Requirement: Bookmark giữ dòng, không giữ bản sao
Bookmark SHALL giữ dòng theo file, Generation và số dòng, như Marker. Bookmark SHALL thuộc về Log Space (hoặc File View) nó được tạo trên, và SHALL được lưu cùng Log Space đó khi đóng tab và khi khởi động lại. Bookmark của Live Log Space SHALL NOT được giữ qua lần khởi động, vì dòng của nó rời khỏi Live Window. Remove Log Space SHALL bỏ các Bookmark của nó, và Undo SHALL đưa chúng lại. Dòng rời khỏi Live Window SHALL ở lại trong Bookmark như một dòng không còn được giữ: thẻ SHALL vẽ số dòng của nó và chữ "no longer held" thay cho text, hàng đó SHALL NOT bấm được để tới dòng, và phần Markdown của Export SHALL bỏ qua nó; ảnh của Export SHALL vẽ nó như thẻ vẽ (xem bookmark-export-report). Bookmark mà mọi dòng đều không còn được giữ SHALL ở lại với ghi chú của nó cho tới khi người dùng bỏ. Dòng của một file bị bỏ khỏi Log Space SHALL rời khỏi Bookmark; Bookmark không còn dòng nào vì lý do đó SHALL biến mất.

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

#### Scenario: Export có dòng không còn trong ảnh, không trong Markdown
- **WHEN** người dùng Export danh sách có Bookmark đó
- **THEN** file Markdown có text của dòng 260 và không có dòng cho dòng 240, còn ảnh có hàng "no longer held" của dòng 240

#### Scenario: Mọi dòng đã rời
- **WHEN** cả dòng 240 và 260 đã rời Live Window
- **THEN** thẻ vẫn còn với ghi chú và hai hàng "no longer held"

#### Scenario: Bỏ file khỏi Log Space
- **WHEN** một Bookmark chỉ giữ dòng của `worker.log` và người dùng bỏ `worker.log` khỏi Log Space
- **THEN** Bookmark đó biến mất
