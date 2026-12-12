## Context

- Ô Search (`view_bar.rs`) có công tắc Regex, nút ↑ ↓ cho Match trước và kế tiếp; trong ô, phím ↑ ↓ và Enter / ⇧Enter cũng đi giữa các Match. Biểu thức sai cú pháp giữ Match của lần hợp lệ gần nhất và báo lỗi cạnh ô.
- Thanh Focus Find (Bottom View) có ô nhập, công tắc Regex riêng, phễu Find Filter và bút Search Highlight.
- Trạng thái của app được lưu thành các file nhỏ trong thư mục config (`bottom_view.tsv`, `bottom_tabs.tsv`, `settings.tsv`, `keymap.json`), qua `picker::config_dir()`.
- Menu sổ xuống đã có mẫu ở picker (`pop_menu`) và `popup_menu` của shell.

Người dùng đã chốt: history cho cả Search và Focus Find; mở bằng icon history; phạm vi cả app.

## Goals / Non-Goals

**Goals:**

- Lấy lại một điều kiện cũ bằng hai cú bấm.
- Không đổi nghĩa của bất kỳ phím nào đang có trong hai ô.
- Không ghi rác (từng ký tự đang gõ dở, biểu thức sai).

**Non-Goals:**

- Không autocomplete, không saved search có tên.
- Không history theo từng Log Space.

## Decisions

### 1. Hai danh sách, cùng một cơ chế

Một kiểu `History { items: Vec<Entry> }` với `Entry { text, regex }`, hai thể hiện: `search` và `find`. Tách vì hai ô dùng khác nhau: Search là điều kiện rộng có `&&`, `||`; Find là một từ để soi trong kết quả. Gộp chung thì mục của ô này làm loãng danh sách của ô kia.

### 2. Mở bằng icon, không bằng phím

Icon đồng hồ ở trong ô, trước công tắc Regex. Bấm mở danh sách ngay dưới ô, mục mới nhất ở trên. Khi danh sách đang mở: ↑ ↓ đi giữa các mục, Enter dùng mục đang chọn, Esc đóng. Khi danh sách đóng, ↑ ↓ và Enter trong ô vẫn là đi giữa các Match như hiện tại.

Không tự mở khi ô nhận con trỏ (người dùng đã chọn chỉ mở bằng icon). Có một lệnh trong Keymap ("Search: Show History", "Focus Find: Show History"), không gán sẵn Shortcut.

Khi chưa có mục nào, icon vẫn hiện nhưng mờ, và bấm mở danh sách ghi "No history yet".

### 3. Ghi khi Enter hoặc rời ô

Một mục được ghi khi: người dùng nhấn Enter (hoặc ⇧Enter) trong ô; hoặc ô mất con trỏ. Điều kiện: text sau khi bỏ khoảng trắng hai đầu khác rỗng, và là biểu thức hợp lệ (với Regex bật: regex hợp lệ). Không ghi theo từng phím gõ, dù Search chạy ngay khi gõ.

Dùng một mục từ danh sách cũng tính là dùng: mục đó lên đầu.

### 4. Trùng thì đưa lên đầu

Hai mục là một khi cùng text (so chính xác, phân biệt hoa thường, sau khi bỏ khoảng trắng hai đầu) và cùng trạng thái Regex. `timeout` thường và `timeout` regex là hai mục, vì cho kết quả khác nhau. Quá 20 thì bỏ mục cũ nhất.

### 5. Dùng lại một mục

Bấm một mục: ô nhận text của mục, công tắc Regex nhận trạng thái của mục, điều kiện chạy ngay, danh sách đóng, con trỏ ở trong ô. Với Focus Find, Find Filter của tab giữ nguyên trạng thái đang có (history không lưu phễu).

Mục có Regex hiện kèm dấu `.*` để phân biệt.

### 6. Lưu thành một file trong thư mục config

`history.tsv`, mỗi dòng: loại (`search` / `find`), cờ regex, text (tab và xuống dòng được thoát). Ghi lại file mỗi khi danh sách đổi; đọc một lần khi khởi động. File hỏng hay dòng không đọc được thì bỏ qua dòng đó, không báo lỗi.

Chỉ lưu trên máy này. Điều kiện tìm có thể chứa dữ liệu nhạy cảm (id người dùng, token dán vào), nên có "Clear history" và nút × từng mục.

### 7. Xoá

Rê chuột lên một mục hiện nút ×; bấm xoá mục đó và danh sách vẫn mở. "Clear history" ở cuối danh sách xoá cả danh sách của ô đó (không xoá danh sách của ô kia), không hỏi lại.

## Risks / Trade-offs

- [Rời ô khi đang gõ dở ghi một mục vô nghĩa, ví dụ `tim`] → Chấp nhận: mục đó trôi dần ra khỏi 20; người dùng xoá được bằng ×. Chỉ ghi khi Enter sẽ bỏ sót người không bao giờ nhấn Enter vì Search chạy khi gõ.
- [Icon thêm vào ô Search vốn đã có Regex và ↑ ↓] → Icon nhỏ, cùng cỡ công tắc Regex; kiểm tra ô ở độ rộng hẹp nhất.
- [Nhiều cửa sổ cùng ghi `history.tsv`] → Danh sách là signal chung trong tiến trình; chỉ một tiến trình ghi file.
- [Dữ liệu nhạy cảm nằm trong file văn bản] → Chỉ ở thư mục config của người dùng; có Clear history; ghi rõ trong mô tả Setting nếu sau này thêm công tắc tắt history.

## Open Questions

- Có cần công tắc trong Settings để tắt hẳn history không? Đề xuất: chưa, thêm khi có người cần.
