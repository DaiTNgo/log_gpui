# selection-menu Specification

## Purpose
Selection Menu: menu chuột phải duy nhất trên text ở Parsed View và Bottom View, để copy, tô Marker hoặc Text Highlight, lọc theo giá trị ô, tạo Highlight Rule và gỡ màu có sẵn. Line Menu: menu chuột phải trên các dòng chọn ở Gutter, để copy dòng và tạo Bookmark. Chọn text hay chọn dòng không tự mở gì.
## Requirements
### Requirement: Selection Menu trên vùng chọn
Chuột phải lên vùng chọn text khác rỗng trong Parsed View, Bottom View hoặc Inspector SHALL mở Selection Menu. Chuột phải lên một ô khi không có vùng chọn text SHALL NOT mở Selection Menu; nó SHALL mở Line Menu của dòng đó. Selection Menu SHALL chỉ chứa các mục dùng được cho vùng chọn đó, theo thứ tự: Copy; nhóm màu; nhóm gỡ màu. Selection Menu SHALL NOT có mục lọc, mục tạo Highlight Rule hay "Log Format…".

#### Scenario: Mở menu trên vùng chọn
- **WHEN** người dùng chọn `POST /checkout` trong ô MESSAGE rồi chuột phải lên chỗ đã chọn
- **THEN** Selection Menu mở với Copy, Mark here, Highlight everywhere và Color…, không có Show only, Hide hay "Highlight rows where…"

#### Scenario: Chuột phải lên ô không có vùng chọn
- **WHEN** không có vùng chọn và người dùng chuột phải lên ô `source` có giá trị `web` của dòng 12
- **THEN** Line Menu của dòng 12 mở, với Copy line và Bookmark

#### Scenario: Vùng chọn trong ô khác MESSAGE
- **WHEN** người dùng chọn `DB` trong ô MODULE rồi chuột phải lên chỗ đã chọn
- **THEN** Selection Menu mở với đúng các mục như khi chọn trong MESSAGE

### Requirement: Copy trong Selection Menu
Selection Menu SHALL có "Copy" ở đầu, kèm phím tắt ⌘C. Copy SHALL chép vùng chọn như ⌘C.

#### Scenario: Copy
- **WHEN** người dùng chọn Copy trong Selection Menu
- **THEN** clipboard chứa đúng text đã chọn

### Requirement: Tô màu từ Selection Menu
Selection Menu SHALL có:
- Hàng "Mark here" với 6 màu, kèm phím `M`. Bấm một màu SHALL tô Marker lên vùng chọn rồi đóng menu.
- Hàng "Highlight everywhere" với 6 màu, kèm phím `H`. Bấm một màu SHALL tạo Text Highlight cho text đã chọn rồi đóng menu. Hàng này SHALL NOT hiện số chỗ khớp.
- Mục "Color…", kèm phím tắt của lệnh "Mark: Color Selection…". Mục này SHALL mở thanh màu đầy đủ cho vùng chọn.

Nhóm màu SHALL có với vùng chọn trong bất kỳ ô nào của một dòng. Trong Inspector, khi vùng chọn đi qua nhiều dòng, nhóm màu SHALL NOT có.

6 màu SHALL là các màu dùng gần đây, bù bằng màu đầu của Highlight Palette khi chưa đủ. Màu vừa dùng SHALL vào danh sách màu dùng gần đây.

#### Scenario: Mark here
- **WHEN** người dùng chọn `timeout` ở dòng 42, chuột phải và bấm màu đỏ ở hàng "Mark here"
- **THEN** `timeout` ở dòng 42 có Marker đỏ, các chỗ `timeout` khác không đổi, và menu đóng

#### Scenario: Highlight everywhere
- **WHEN** người dùng chọn `timeout`, chuột phải và bấm màu tím ở hàng "Highlight everywhere"
- **THEN** mọi chỗ có `timeout` trong Project có nền tím

#### Scenario: Marker trong ô LEVEL
- **WHEN** người dùng chọn `ERROR` trong ô LEVEL của dòng 42, chuột phải và bấm màu đỏ ở hàng "Mark here"
- **THEN** `ERROR` trong ô LEVEL của dòng 42 có Marker đỏ, và Inspector của dòng 42 cũng tô đúng chữ `ERROR` đó

#### Scenario: Vùng chọn nhiều dòng trong Inspector
- **WHEN** trong Inspector, vùng chọn đi từ dòng lỗi sang Continuation Line thứ hai và người dùng chuột phải
- **THEN** menu có Copy nhưng không có "Mark here" hay "Highlight everywhere"

### Requirement: Gỡ màu từ Selection Menu
Khi con trỏ lúc chuột phải nằm trên một Marker, Selection Menu SHALL có "Remove marker". Khi con trỏ nằm trên một Text Highlight, Selection Menu SHALL có "Remove highlight".

#### Scenario: Gỡ Marker
- **WHEN** người dùng chuột phải lên một đoạn có Marker và chọn "Remove marker"
- **THEN** Marker đó biến mất

### Requirement: Line Menu trên các dòng chọn ở Gutter
Line Menu SHALL mở khi chuột phải lên một dòng của view hay Bottom View mà con trỏ không ở trên vùng chọn text. Nó SHALL tác động lên:
- cả Line Selection, khi dòng dưới con trỏ thuộc Line Selection đó;
- chỉ dòng dưới con trỏ trong mọi trường hợp khác; khi đó Line Selection cũ SHALL được thay bằng đúng dòng này, và việc thay SHALL NOT hoàn tác được.

Line Menu SHALL gồm, theo thứ tự:
- "Copy line" khi có một dòng, "Copy N lines" khi có nhiều dòng: chép text lưu trữ của các dòng đó, kèm Continuation Line.
- "Bookmark", kèm phím `B`, tạo Bookmark từ các dòng đó (hoặc thêm vào Target Bookmark khi có).
- "Add to Bookmark", là một menu con: Bookmark dùng gần nhất ở đầu kèm phím `⇧B`, rồi các Bookmark của Log Space, mỗi mục ghi số và ghi chú; chọn một mục SHALL thêm các dòng vào Bookmark đó. Khi Log Space chưa có Bookmark nào, mục này SHALL NOT hiện.

Line Menu SHALL NOT có mục màu, mục lọc hay "Log Format…".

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

