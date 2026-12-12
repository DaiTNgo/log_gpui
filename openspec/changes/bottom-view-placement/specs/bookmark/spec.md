## MODIFIED Requirements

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
