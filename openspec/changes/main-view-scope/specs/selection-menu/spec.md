## MODIFIED Requirements

### Requirement: Line Menu trên các dòng chọn ở Gutter
Line Menu SHALL mở khi chuột phải lên một dòng của view hay Bottom View mà con trỏ không ở trên vùng chọn text. Nó SHALL tác động lên:
- cả Line Selection, khi dòng dưới con trỏ thuộc Line Selection đó;
- chỉ dòng dưới con trỏ trong mọi trường hợp khác; khi đó Line Selection cũ SHALL được thay bằng đúng dòng này, và việc thay SHALL NOT hoàn tác được.

Line Menu SHALL gồm, theo thứ tự:
- "Copy line" khi có một dòng, "Copy N lines" khi có nhiều dòng: chép text lưu trữ của các dòng đó, kèm Continuation Line.
- "Bookmark", kèm phím `B`, tạo Bookmark từ các dòng đó (hoặc thêm vào Target Bookmark khi có).
- "Add to Bookmark", là một menu con: Bookmark dùng gần nhất ở đầu kèm phím `⇧B`, rồi các Bookmark của Log Space, mỗi mục ghi số và ghi chú; chọn một mục SHALL thêm các dòng vào Bookmark đó. Khi Log Space chưa có Bookmark nào, mục này SHALL NOT hiện.
- Khi chuột phải lên một ô có giá trị của một Filterable Column (không phải ô `_` của Continuation Line): một vạch ngăn, rồi "Hide <cột> “<giá trị>”" (ghi vào Scope, xem `main-view-scope`) và "Focus on <cột> “<giá trị>”" (ghi vào Filter, xem `log-filter`), mỗi mục đổi thành "Stop hiding …" hay "Stop focusing on …" khi giá trị đã ở trạng thái đó.

Line Menu SHALL NOT có mục màu hay "Log Format…", và SHALL NOT có mục nào khác ghi vào Scope hay Filter.

#### Scenario: Tạo Bookmark từ menu
- **WHEN** người dùng chọn dòng 9 tới 11 ở Gutter, chuột phải lên dòng 10 và chọn "Bookmark"
- **THEN** một Bookmark mới chứa dòng 9 tới 11 được tạo và các dòng đó có vạch ở Gutter

#### Scenario: Thêm vào Bookmark có sẵn
- **WHEN** Log Space có Bookmark 2 và người dùng chuột phải lên dòng đã chọn ở Gutter, mở "Add to Bookmark" rồi chọn Bookmark 2
- **THEN** các dòng đó được thêm vào Bookmark 2 theo thứ tự dòng

#### Scenario: Chưa chọn gì
- **WHEN** không có Line Selection và người dùng chuột phải lên số dòng 30 ở Gutter
- **THEN** Line Menu mở với "Copy line", "Bookmark" và "Add to Bookmark", tác động lên dòng 30, và không có Hide hay Focus on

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

#### Scenario: Trên ô của một Filterable Column
- **WHEN** người dùng chuột phải lên ô `tag` = `chatty` không có vùng chọn text
- **THEN** Line Menu có "Hide tag “chatty”" và "Focus on tag “chatty”" sau các mục Bookmark

### Requirement: Selection Menu trên vùng chọn
Chuột phải lên vùng chọn text khác rỗng trong Parsed View, Bottom View hoặc Inspector SHALL mở Selection Menu. Chuột phải lên một ô khi không có vùng chọn text SHALL NOT mở Selection Menu; nó SHALL mở Line Menu của dòng đó. Selection Menu SHALL chỉ chứa các mục dùng được cho vùng chọn đó, theo thứ tự: Copy; nhóm màu; nhóm gỡ màu; và, chỉ khi vùng chọn nằm trong một ô MESSAGE của Main View hoặc Bottom View, nhóm "Hide lines containing “<text>”" (ghi vào thẻ Message của Scope) và "Focus on lines containing “<text>”" (ghi vào thẻ Message của Filter). Selection Menu SHALL NOT có mục tạo Highlight Rule hay "Log Format…".

#### Scenario: Mở menu trên vùng chọn
- **WHEN** người dùng chọn `POST /checkout` trong ô MESSAGE rồi chuột phải lên chỗ đã chọn
- **THEN** Selection Menu mở với Copy, Mark here, Highlight everywhere, Color…, rồi "Hide lines containing “POST /checkout”" và "Focus on lines containing “POST /checkout”", không có "Highlight rows where…"

#### Scenario: Chuột phải lên ô không có vùng chọn
- **WHEN** không có vùng chọn và người dùng chuột phải lên ô `source` có giá trị `web` của dòng 12
- **THEN** Line Menu của dòng 12 mở, với Copy line và Bookmark

#### Scenario: Vùng chọn trong ô khác MESSAGE
- **WHEN** người dùng chọn `DB` trong ô MODULE rồi chuột phải lên chỗ đã chọn
- **THEN** Selection Menu mở với Copy, nhóm màu và nhóm gỡ màu, không có Hide hay Focus on

#### Scenario: Vùng chọn trong Inspector
- **WHEN** người dùng chọn `timeout` trong Inspector rồi chuột phải
- **THEN** Selection Menu không có Hide hay Focus on
