## MODIFIED Requirements

### Requirement: Line Menu trên các dòng chọn ở Gutter
Line Menu SHALL mở khi chuột phải lên một dòng của view hay Bottom View mà con trỏ không ở trên vùng chọn text. Nó SHALL tác động lên:
- cả Line Selection, khi dòng dưới con trỏ thuộc Line Selection đó;
- chỉ dòng dưới con trỏ trong mọi trường hợp khác; khi đó Line Selection cũ SHALL được thay bằng đúng dòng này, và việc thay SHALL NOT hoàn tác được.

Line Menu SHALL gồm, theo thứ tự:
- "Copy line" khi có một dòng, "Copy N lines" khi có nhiều dòng: chép text lưu trữ của các dòng đó, kèm Continuation Line.
- "Bookmark", kèm phím `B`, tạo Bookmark từ các dòng đó (hoặc thêm vào Target Bookmark khi có).
- "Add to Bookmark", là một menu con: Bookmark dùng gần nhất ở đầu kèm phím `⇧B`, rồi các Bookmark của Log Space, mỗi mục ghi số và ghi chú; chọn một mục SHALL thêm các dòng vào Bookmark đó. Khi Log Space chưa có Bookmark nào, mục này SHALL NOT hiện.
- Khi chuột phải lên một ô có giá trị của một Filterable Column: một nhóm riêng, giữa "Copy line" và "Bookmark", gồm "Hide <cột> “<giá trị>”" và "Show <cột> “<giá trị>”" như requirement "Ẩn hoặc hiện một giá trị từ ô của nó" của log-filter mô tả. Nhóm này chỉ tác động lên giá trị dưới con trỏ, không lên cả Line Selection.

Line Menu SHALL NOT có mục màu hay "Log Format…". Mục lọc duy nhất của nó SHALL là nhóm Hide/Show ở trên.

#### Scenario: Tạo Bookmark từ menu
- **WHEN** người dùng chọn dòng 9 tới 11 ở Gutter, chuột phải lên dòng 10 và chọn "Bookmark"
- **THEN** một Bookmark mới chứa dòng 9 tới 11 được tạo và các dòng đó có vạch ở Gutter

#### Scenario: Thêm vào Bookmark có sẵn
- **WHEN** Log Space có Bookmark 2 và người dùng chuột phải lên dòng đã chọn ở Gutter, mở "Add to Bookmark" rồi chọn Bookmark 2
- **THEN** các dòng đó được thêm vào Bookmark 2 theo thứ tự dòng

#### Scenario: Chưa chọn gì
- **WHEN** không có Line Selection và người dùng chuột phải lên dòng 30
- **THEN** Line Menu mở với "Copy line", "Bookmark" và "Add to Bookmark", và tác động lên dòng 30

#### Scenario: Chuột phải ngoài vùng chọn
- **WHEN** dòng 9 tới 11 đang chọn ở Gutter và người dùng chuột phải lên dòng 30
- **THEN** Line Selection chỉ còn dòng 30, và menu ghi "Copy line"

#### Scenario: Nhiều dòng
- **WHEN** dòng 9 tới 11 đang chọn và người dùng chuột phải lên dòng 10
- **THEN** menu ghi "Copy 3 lines", và dòng 9 tới 11 vẫn đang chọn

#### Scenario: Không có Log Format
- **WHEN** người dùng mở Line Menu trên một dòng bất kỳ
- **THEN** menu không có "Log Format…"

#### Scenario: Chưa có Bookmark
- **WHEN** Log Space chưa có Bookmark nào và người dùng mở Line Menu
- **THEN** menu có "Copy line" và "Bookmark", không có "Add to Bookmark"

#### Scenario: Chuột phải lên ô tag
- **WHEN** người dùng chuột phải lên ô `tag` có giá trị `chatty` của dòng 30, không có vùng chọn text
- **THEN** Line Menu có, theo thứ tự, "Copy line", rồi "Hide tag “chatty”" và "Show tag “chatty”", rồi "Bookmark"

#### Scenario: Chuột phải lên ô MESSAGE
- **WHEN** người dùng chuột phải lên ô MESSAGE của dòng 30
- **THEN** Line Menu không có mục Hide hay Show
