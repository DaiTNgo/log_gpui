## ADDED Requirements

### Requirement: Kéo ra Finder hoặc Explorer
Kéo những dòng đã chọn (hoặc dòng đang kéo, nếu nó chưa được chọn) từ Device Files ra Finder, Explorer hay desktop SHALL tải chúng, kể cả thư mục, vào nơi được thả. Mỗi lần tải SHALL hiện trong Transfers như một download, và tên đã có ở nơi thả SHALL được hỏi như "Download to…".

#### Scenario: Kéo một file log ra desktop
- **WHEN** người dùng kéo `app.log` ra desktop
- **THEN** một Transfer tải `app.log` về desktop chạy, và file xuất hiện ở desktop khi xong

#### Scenario: Kéo một thư mục
- **WHEN** người dùng kéo `archive/` ra một thư mục trong Finder
- **THEN** một dòng Transfer tải cả cây `archive/` vào thư mục đó
