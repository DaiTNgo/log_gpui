## MODIFIED Requirements

### Requirement: Bookmark giữ dòng, không giữ bản sao
Bookmark SHALL giữ dòng theo file, Generation và số dòng, như Marker. Bookmark SHALL thuộc về Log Space (hoặc File View) nó được tạo trên, và SHALL được lưu cùng Log Space đó khi đóng tab và khi khởi động lại. Bookmark của Live Log Space SHALL NOT được giữ qua lần khởi động, vì dòng của nó rời khỏi Live Window. Remove Log Space SHALL bỏ các Bookmark của nó, và Undo SHALL đưa chúng lại. Dòng rời khỏi Live Window, hoặc có file bị bỏ khỏi Log Space, SHALL rời khỏi Bookmark; Bookmark không còn dòng nào SHALL biến mất.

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
