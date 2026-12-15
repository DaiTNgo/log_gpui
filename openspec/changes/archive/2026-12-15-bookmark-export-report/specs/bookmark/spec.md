## MODIFIED Requirements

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
