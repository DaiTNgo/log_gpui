## Context

Trong `log_nsh`:

- Mỗi hàng của Main View có `.on_context_menu(… w.lines_menu(at.index(), …))` (`grid.rs`). `lines_menu` đặt Line Selection thành đúng hàng đó nếu hàng chưa nằm trong vùng chọn, rồi mở: Copy line / Copy N lines, Bookmark, một mục "Add to bookmark N" cho mỗi Bookmark, và "Log Format…".
- Chỉ ô MESSAGE (`message_cell`) và Inspector là `selectable(true)` với `selection_menu(w.text_menu())`. `text_menu` thêm vào menu chọn text của hệ thống (Copy là của hệ thống): Mark here, Everywhere, Color…, Show only rows where…, Hide rows where…, Highlight rows where….
- `text_selected` bỏ vùng chọn khi text rỗng hoặc có ký tự xuống dòng, nên Marker không bao giờ qua nhiều dòng.
- `rows_where` luôn so text đã bôi với MESSAGE (Custom Value của thẻ Message, hoặc Highlight Rule).

Trong spec: `selection-menu` còn mô tả menu trên ô không có vùng chọn, "Show only level = error" theo cột, và `parsed-view-fidelity` đòi chọn text kéo qua nhiều hàng. Các phần này viết cho canvas của `log_gpui`.

Người dùng đã chốt: bỏ Log Format… khỏi menu dòng; bỏ ba mục "rows where…"; chỉ hai kiểu chọn; bôi được ở mọi ô; không Undo cho vùng chọn bị thay.

## Goals / Non-Goals

**Goals:**

- Nhìn vào thứ đang chọn là đoán được menu: dòng thì Copy và Bookmark, text thì Copy và màu.
- Spec khớp với hành vi của `log_nsh`, không còn mô tả menu của canvas cũ.
- Copy được một timestamp hay giá trị của một cột từ Main View.

**Non-Goals:**

- Không đổi cách tạo Bookmark, Marker, Text Highlight (phím, màu, Target Bookmark).
- Không đổi mục Filter và Highlights của right dock.
- Không sửa `log_gpui`.

## Decisions

### 1. Menu theo thứ đang chọn, không theo chỗ bấm

| Trạng thái | Điều kiện | Menu |
|---|---|---|
| Text | Con trỏ ở trên vùng text đang bôi | Selection Menu |
| Nhiều dòng | Hàng dưới con trỏ thuộc Line Selection có từ hai dòng | Line Menu trên cả vùng chọn |
| Chưa chọn | Mọi trường hợp còn lại | Line Menu trên hàng dưới con trỏ |

Vùng text đang bôi thắng Line Selection khi cả hai cùng có, vì con trỏ đang ở trên nó. Line Selection một dòng hành xử như "chưa chọn".

### 2. Chuột phải ngoài vùng chọn thay vùng chọn

Giữ hành vi của `lines_menu`: hàng dưới con trỏ thành Line Selection, để phần tô ở Gutter cho thấy menu tác động lên đâu. Không thêm Undo (người dùng đã quyết).

### 3. "Add to Bookmark" là menu con

`MenuItem::submenu("Add to Bookmark", items)` (đã dùng ở `commands/dock.rs`). Mục đầu của menu con là Bookmark dùng gần nhất kèm `⇧B`, rồi các Bookmark theo số và ghi chú. Khi Log Space chưa có Bookmark nào, mục "Add to Bookmark" không hiện.

Cân nhắc khác: giữ danh sách phẳng nhưng cắt ở 5 mục. Loại, vì Bookmark thứ 6 trở đi không còn lối vào từ menu.

### 4. Xoá hẳn ba mục "rows where…"

Bỏ khỏi `text_menu`. Nếu `rows_where` không còn nơi gọi thì xoá cả hàm và `RowsWhere`, không để code chết. Filter Custom Value và Highlight Rule vẫn tạo từ right dock như cũ.

### 5. Mọi ô đều bôi được

Mỗi ô của hàng (không chỉ MESSAGE) thành `selectable(true)` với cùng `selection_menu`. `text_selected` cần `offset` là vị trí byte của text ô trong dòng lưu; `message_cell` đang tìm bằng `raw.rfind(msg)`. Với ô khác, lấy vị trí từ kết quả tách cột (mỗi ô là một đoạn của dòng lưu, theo `parsed-view-fidelity`), không tìm bằng chuỗi vì giá trị ngắn như `DB` có thể xuất hiện nhiều chỗ trong dòng.

Ô của Continuation Line ngoài MESSAGE chỉ hiện `_` mờ: không bôi được, vì nó không phải text của dòng.

Cân nhắc khác: chỉ cho Copy ở các ô khác, không cho Marker. Loại, vì thêm một ngoại lệ vào menu text, đúng thứ change này muốn bỏ.

### 6. Vùng chọn text không ra khỏi ô

Mỗi ô là một vùng chọn riêng của shell, nên kéo chuột không nối hai ô hay hai hàng. Đây đã là hành vi hiện tại; spec được sửa cho khớp. Cần chép một phần của nhiều dòng liền nhau thì dùng Inspector, nơi dòng và các Continuation Line nằm trong một khối text.

Trong Inspector, vùng chọn có thể qua nhiều dòng: menu chỉ còn Copy (Marker không qua dòng), thay cho việc hiện các mục màu rồi báo lỗi khi bấm.

### 7. ⌘C theo thứ đang chọn

Có text đang bôi: chép text đó. Không có text nhưng có Line Selection: chép text lưu của các dòng, mỗi dòng một dòng, kèm Continuation Line, như "Copy lines".

## Risks / Trade-offs

- [Người quen "Hide rows where…" để bỏ dòng nhiễu mất lối tắt] → Thẻ Message trong mục Filter làm được đúng việc đó; người dùng đã chọn bỏ.
- [Bôi text trong ô hẹp (LEVEL) dễ thành click chọn dòng] → Click không kéo vẫn đặt dòng hiện tại; chỉ khi kéo mới thành vùng chọn text. Kiểm tra bằng tay ở ô hẹp nhất.
- [Vị trí byte của ô sai làm Marker lệch] → Lấy từ kết quả tách cột; test Marker ở ô LEVEL và ở Detected Field.
- [Test và mô hình menu cũ trong `log_core` còn mô tả menu trên ô] → Sửa cùng change nếu `log_nsh` dùng; nếu chỉ `log_gpui` dùng thì để nguyên.

## Open Questions

- Bottom View: hàng ở đó cũng cần mọi ô bôi được như Main View. Mặc định là có (cùng hàm vẽ ô); cần xác nhận khi làm rằng `focus_pane::row` dùng chung được.
