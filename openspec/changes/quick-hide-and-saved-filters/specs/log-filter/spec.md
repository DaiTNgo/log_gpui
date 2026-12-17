## MODIFIED Requirements

### Requirement: Không còn các điểm vào cũ
Hệ thống SHALL NOT có panel "View", danh sách module cố định, "Saved View" hay panel Marker. Điều kiện của Filter SHALL chỉ nằm và chỉ hiện ở mục Filter của context sidebar. Selection Menu SHALL NOT có mục lọc. Line Menu SHALL chỉ có Hide và Show trên ô của một Filterable Column, như một lối tắt đặt Value State trong Filter. Ghim cột trên Column Header, đổi độ rộng cột và Auto-fit SHALL vẫn hoạt động. Cạnh thanh Search SHALL NOT có Quick Settings hay Time Histogram. Density SHALL nằm ở Settings › Log view và Command Palette; hiện/ẩn Source Column SHALL nằm ở panel Columns.

#### Scenario: Các mục của context sidebar
- **WHEN** người dùng mở context sidebar trên Parsed View
- **THEN** các mục là Filter, Highlights và Columns, không có View hay Marker

#### Scenario: Ghim cột vẫn dùng được
- **WHEN** người dùng bấm Pin Toggle trên Column Header `LEVEL`
- **THEN** cột `LEVEL` được ghim như trước

#### Scenario: Density ở Settings
- **WHEN** người dùng mở Settings › Log view
- **THEN** có lựa chọn Density, và thanh Search không có nút Quick Settings

#### Scenario: Menu chuột phải không lọc
- **WHEN** người dùng chọn `POST /checkout` trong ô MESSAGE rồi chuột phải
- **THEN** Selection Menu không có "Show only", "Show" hay "Hide"

## ADDED Requirements

### Requirement: Ẩn hoặc hiện một giá trị từ ô của nó
Khi người dùng chuột phải lên một ô của một Filterable Column trong Main View hoặc Bottom View, mà ô đó có giá trị và không có vùng chọn text dưới con trỏ, Line Menu SHALL có hai mục "Hide <cột> “<giá trị>”" và "Show <cột> “<giá trị>”". Nhãn SHALL cắt giá trị dài hơn 40 ký tự bằng "…", còn điều kiện SHALL dùng giá trị đầy đủ. Ô của một Continuation Line (ô `_`), ô rỗng, và ô của cột không phải Filterable Column (`timestamp`, MESSAGE, cột quá 1000 giá trị) SHALL NOT có hai mục này.

- "Hide" SHALL đặt Value State của Filter Value đó thành Hide. "Show" SHALL đặt nó thành Show. Giá trị khác hoa thường SHALL là cùng một Filter Value, như quy tắc gộp giá trị.
- Khi giá trị đã ở Hide, mục "Hide" SHALL đổi thành "Stop hiding <cột> “<giá trị>”" và đặt về Off. Khi giá trị đã ở Show, mục "Show" SHALL đổi thành "Stop showing <cột> “<giá trị>”" và đặt về Off.
- Thao tác SHALL đổi Filter của view chứa ô đó: Filter của Log Space, hoặc của File View. Khi cột chưa có trong mục Filter, nó SHALL được thêm vào. Khi Filter đang tạm tắt, thao tác SHALL áp dụng lại nó, như mọi lần đổi điều kiện.
- Thao tác SHALL NOT mở context sidebar khi nó đang đóng. Khi mục Filter đang mở, mục SHALL cuộn tới cột đó và mở rộng cột.
- Thao tác SHALL báo một thông báo ngắn, ví dụ "Hiding tag “chatty”". Undo (⌘Z) SHALL đưa Filter về đúng như trước thao tác.

#### Scenario: Ẩn một tag ồn
- **WHEN** Filter rỗng, và người dùng chuột phải lên ô `tag` = `chatty` rồi chọn "Hide tag “chatty”"
- **THEN** Bottom View không còn dòng nào có tag `chatty`, mục Filter có cột `tag` với `chatty` ở Hide, chip "Filter" hiện ở status bar, và thông báo ghi "Hiding tag “chatty”"

#### Scenario: Undo
- **WHEN** người dùng vừa chọn "Hide tag “chatty”" rồi nhấn ⌘Z
- **THEN** Filter trở lại rỗng, và các dòng `chatty` lại có trong Bottom View

#### Scenario: Chỉ hiện một app theo pid
- **WHEN** người dùng chuột phải lên ô `pid` = `4127` rồi chọn "Show pid “4127”"
- **THEN** `4127` ở Show trong cột `pid`, và Bottom View chỉ liệt kê các dòng của pid đó

#### Scenario: Bỏ ẩn
- **WHEN** `chatty` đang ở Hide và người dùng chuột phải lên một ô `tag` = `chatty` trong Main View
- **THEN** menu có "Stop hiding tag “chatty”", và chọn nó đặt `chatty` về Off

#### Scenario: Gộp hoa thường
- **WHEN** cột `tag` có `Chatty` và `chatty`, và người dùng chọn "Hide tag “chatty”"
- **THEN** cả dòng `Chatty` lẫn `chatty` đều bị ẩn

#### Scenario: Ô của Continuation Line
- **WHEN** người dùng chuột phải lên ô `tag` (ô `_`) của một dòng stack trace
- **THEN** Line Menu không có Hide hay Show

#### Scenario: Từ Bottom View
- **WHEN** người dùng chuột phải lên ô `tag` = `BufferQueue` của một dòng trong Bottom View rồi chọn "Hide tag “BufferQueue”"
- **THEN** dòng đó và mọi dòng `BufferQueue` khác rời Bottom View, còn Main View vẫn có mọi dòng

#### Scenario: Sidebar đóng
- **WHEN** context sidebar đang đóng và người dùng chọn "Hide tag “chatty”"
- **THEN** sidebar vẫn đóng, và chip "Filter" ở status bar mở được nó
