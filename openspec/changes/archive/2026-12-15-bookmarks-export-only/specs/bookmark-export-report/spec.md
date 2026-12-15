## MODIFIED Requirements

### Requirement: Export ra bộ Markdown và ảnh
"Export…" của Bookmarks Tab SHALL hỏi một tên gốc rồi ghi hai loại file cùng tên gốc: `<tên>.md` và `<tên>-1.png`, thêm `-2.png`, `-3.png` khi danh sách cần nhiều ảnh. Hộp thoại SHALL NOT chọn nội dung theo đuôi file: đuôi `.md` hoặc `.png` người dùng gõ SHALL bị bỏ và phần còn lại làm tên gốc. Tên gốc mặc định SHALL là `<tên Log Space>-bookmarks`, không có đuôi. Nút SHALL có tooltip "Export…". Nút Export SHALL không làm gì khi không có Bookmark; nếu Export vẫn được gọi khi không có Bookmark, nó SHALL NOT ghi file và status bar SHALL nói không có gì để xuất.

#### Scenario: Ghi hai loại file
- **WHEN** Log Space "payments" có ba Bookmark và người dùng chọn Export… rồi lưu với tên `payments-bookmarks`
- **THEN** thư mục đó có `payments-bookmarks.md` và `payments-bookmarks-1.png`

#### Scenario: Đuôi do người dùng gõ bị bỏ
- **WHEN** người dùng lưu với tên `incident.md`
- **THEN** file ghi ra là `incident.md` và `incident-1.png`, không có `incident.md.png`

#### Scenario: Không có Bookmark
- **WHEN** Log Space không có Bookmark và Export được gọi
- **THEN** không file nào được ghi và status bar nói "No bookmarks to export"

### Requirement: Markdown có ghi chú, vị trí và log đủ text
File Markdown của Export: mỗi Bookmark SHALL là một bước ("Step <số>") theo thứ tự của Bookmarks Tab, có tiêu đề gồm số thứ tự, file, khoảng dòng, giờ của dòng đầu còn giữ và Δt khi thẻ có Δt, và tên agent khi Bookmark do agent tạo. Ghi chú SHALL nằm ở khối trích dẫn riêng bắt đầu bằng "Why these lines matter:", giữ nguyên các lần xuống dòng, và SHALL NOT nằm trong dòng tiêu đề; Bookmark không có ghi chú SHALL không có khối đó. Các dòng còn được giữ SHALL nằm trong một code block, mỗi dòng có số dòng của file đứng trước, với text đủ, không cắt. Nhãn trong Markdown SHALL là tiếng Anh như phần còn lại của giao diện. Dòng không còn được giữ SHALL NOT vào code block. File SHALL có ảnh của danh sách ở đầu bằng liên kết tương đối tới các file `-N.png` khi ảnh được tạo.

#### Scenario: Ghi chú ở khối riêng
- **WHEN** Bookmark 2 có ghi chú "gateway trả 502 ngay lần gọi đầu" trên `worker.log` dòng 88 tới 90
- **THEN** Markdown có tiêu đề "Step 2" ghi `worker.log`, `88–90` và giờ, rồi một khối trích dẫn "Why these lines matter: gateway trả 502 ngay lần gọi đầu", rồi code block chứa ba dòng đó đủ text, mỗi dòng có số dòng đứng trước

#### Scenario: Dòng dài không bị cắt
- **WHEN** một dòng của Bookmark dài 600 ký tự
- **THEN** code block trong Markdown chứa đủ 600 ký tự của dòng đó

#### Scenario: Dòng không còn được giữ
- **WHEN** Bookmark của Live Log Space giữ dòng 240 và 260, và dòng 240 đã rời Live Window
- **THEN** code block chỉ có dòng 260 và tiêu đề vẫn ghi khoảng `240–260`

#### Scenario: Bookmark chỉ còn dòng không giữ
- **WHEN** mọi dòng của một Bookmark đã rời Live Window
- **THEN** Markdown vẫn có tiêu đề và ghi chú của Bookmark đó, và không có code block

