# bookmark-export-report Specification

## Purpose
Export… của Bookmarks Tab: một bộ Markdown (ghi chú, vị trí, giờ, Δt, dòng log đủ text) và ảnh PNG của danh sách như tab vẽ, để gửi cho người khác phân tích từng bước.
## Requirements
### Requirement: Export ra bộ Markdown và ảnh
"Export…" của Bookmarks Tab SHALL hỏi một tên gốc rồi ghi hai loại file cùng tên gốc: `<tên>.md` và `<tên>-1.png`, thêm `-2.png`, `-3.png` khi danh sách cần nhiều ảnh. Hộp thoại SHALL NOT chọn nội dung theo đuôi file: đuôi `.md` hoặc `.png` người dùng gõ SHALL bị bỏ và phần còn lại làm tên gốc. Tên gốc mặc định SHALL là `<tên Log Space>-bookmarks`, không có đuôi. Menu SHALL ghi "Export…". Menu "⋯" SHALL NOT mở khi không có Bookmark; nếu Export vẫn được gọi khi không có Bookmark, nó SHALL NOT ghi file và status bar SHALL nói không có gì để xuất.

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
File Markdown của Export và "Copy as Markdown" SHALL dùng chung một bản. Mỗi Bookmark SHALL là một bước ("Step <số>") theo thứ tự của Bookmarks Tab, có tiêu đề gồm số thứ tự, file, khoảng dòng, giờ của dòng đầu còn giữ và Δt khi thẻ có Δt, và tên agent khi Bookmark do agent tạo. Ghi chú SHALL nằm ở khối trích dẫn riêng bắt đầu bằng "Why these lines matter:", giữ nguyên các lần xuống dòng, và SHALL NOT nằm trong dòng tiêu đề; Bookmark không có ghi chú SHALL không có khối đó. Các dòng còn được giữ SHALL nằm trong một code block, mỗi dòng có số dòng của file đứng trước, với text đủ, không cắt. Nhãn trong Markdown SHALL là tiếng Anh như phần còn lại của giao diện. Dòng không còn được giữ SHALL NOT vào code block. File từ Export SHALL có ảnh của danh sách ở đầu bằng liên kết tương đối tới các file `-N.png`; "Copy as Markdown" SHALL NOT có liên kết ảnh.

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

#### Scenario: Copy as Markdown không có liên kết ảnh
- **WHEN** người dùng chọn "Copy as Markdown"
- **THEN** clipboard có cùng các bước như file Markdown của Export, không có liên kết tới file ảnh

### Requirement: Ảnh danh sách như Bookmarks Tab
Mỗi file ảnh SHALL là PNG vẽ lại danh sách Bookmark theo thứ tự của Bookmarks Tab, y như thẻ trên UI: số thứ tự, ghi chú, file và khoảng dòng, giờ và Δt, và các dòng với số dòng, màu level, Marker, Text Highlight cùng mọi màu khác mà thẻ vẽ. Màu của một dòng SHALL lấy từ cùng nguồn với thẻ (`paint_of`). Hàng "⋯" giữa hai dòng không liền nhau của cùng một file SHALL được vẽ như thẻ vẽ khi đóng, và dòng không còn được giữ SHALL được vẽ bằng số dòng và chữ "no longer held" mờ. Dòng dài SHALL được cắt bằng "…" ở bề rộng ảnh như thẻ cắt dòng. Ảnh SHALL NOT vẽ nút ×, "+ Add lines", "↑ More above", "↓ More below", viền Target Bookmark hay trạng thái rê chuột. Ảnh SHALL được vẽ ở gấp đôi độ phân giải điểm.

#### Scenario: Ảnh khớp thẻ
- **WHEN** Bookmarks Tab có hai thẻ, thẻ 1 có Marker cam trên một đoạn của dòng 40
- **THEN** ảnh có hai thẻ theo thứ tự đó, và đoạn đó của dòng 40 có màu cam trong ảnh

#### Scenario: Dòng dài bị cắt như UI
- **WHEN** một dòng dài hơn bề rộng ảnh
- **THEN** ảnh cắt dòng đó bằng "…" ở cùng chỗ mà thẻ cắt nó, và file Markdown vẫn có đủ dòng đó

#### Scenario: Không có nút tương tác
- **WHEN** một thẻ đang là Target Bookmark và đang rê chuột lên một dòng của nó
- **THEN** ảnh không có viền Target Bookmark, không có nút × và không có "+ Add lines"

#### Scenario: Dòng không còn được giữ có trong ảnh
- **WHEN** một thẻ có dòng 240 đã rời Live Window và dòng 260 còn giữ
- **THEN** ảnh có hàng "240 no longer held" mờ và hàng dòng 260 với text

### Requirement: Tách ảnh theo giới hạn nền tảng
Một ảnh SHALL NOT cao hơn 8.192 điểm (16.384 pixel ở gấp đôi độ phân giải). Khi danh sách cao hơn, Export SHALL tách thành nhiều ảnh `-1.png`, `-2.png`... ở ranh giới giữa các thẻ. Một thẻ tự nó cao hơn giới hạn SHALL được tách ở ranh giới dòng và đầu thẻ SHALL được lặp lại ở đầu ảnh kế tiếp. Markdown SHALL liên kết tới mọi ảnh theo thứ tự.

#### Scenario: Danh sách dài nhiều ảnh
- **WHEN** danh sách có nhiều thẻ với tổng chiều cao 20.000 điểm
- **THEN** Export ghi `-1.png`, `-2.png` và `-3.png`, mỗi ảnh không cao quá 8.192 điểm, không thẻ nào bị cắt giữa chừng, và Markdown liên kết tới cả ba

#### Scenario: Một thẻ quá cao
- **WHEN** một Bookmark có 500 dòng, cao hơn giới hạn
- **THEN** thẻ đó được chia thành nhiều ảnh, và đầu thẻ với số thứ tự và ghi chú có mặt ở đầu mỗi ảnh

### Requirement: Lỗi ảnh không làm mất Markdown
Markdown SHALL được ghi dù ảnh có vẽ được hay không (ảnh được vẽ trước, rồi ảnh và Markdown cùng được ghi), và SHALL ở lại khi ảnh không vẽ được hoặc không ghi được (nền tảng không vẽ ngoài màn hình, vượt giới hạn, quá thời gian chờ, lỗi ghi). Khi đó status bar SHALL nói không tạo được ảnh kèm lý do, và Markdown SHALL NOT có liên kết tới ảnh không tồn tại. Việc vẽ và ghi file SHALL NOT chặn UI thread.

#### Scenario: Nền tảng không vẽ được ảnh
- **WHEN** vẽ ảnh thất bại
- **THEN** file `.md` vẫn được ghi không có liên kết ảnh, và status bar nói không tạo được ảnh

#### Scenario: Ghi ngoài UI thread
- **WHEN** người dùng Export danh sách có 300 dòng
- **THEN** file được ghi từ một thread của blocking pool, không phải UI thread

