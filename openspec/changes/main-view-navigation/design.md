## Context

`log_nsh` đã có:

- `palette_ui::jump_marked(w, mark, forward)`: tìm dòng có Level Marker kế tiếp từ `w.selected`, chạy nền theo từng khối 4096 dòng, rồi `w.show_line(n)`; không thấy thì báo "No error after this line" trên status bar. Không quay vòng.
- Lệnh khai báo bằng `c("navigate.next_error", "Navigate", "Next Error", "", Some(K::GoNextError), …)`; `K` là `log_core::keymap::Command`, nguồn của trang Keymap.
- Bookmark: `Ws::in_bookmark(n)` cho biết dòng `n` thuộc một Bookmark (vẽ thanh ở Gutter).
- Break: `live::Info.breaks` là map từ chỉ số dòng sang nhãn; `live::ui::row_break(w, n)` vẽ Break phía trên dòng `n`.
- Hàng của Main View có `.on_press(move || selected.set(Some(at.index())))`: click đã đặt dòng hiện tại.
- Setting khai báo trong `prefs::DEFS` (`Kind::Number { def, unit }`), trang `SetPage::LogView`.

## Goals / Non-Goals

**Goals:**

- Bốn lệnh nhảy mốc hành xử giống hệt Next/Previous Error: cùng điểm xuất phát, cùng cách báo khi hết, cùng cách đưa dòng vào tầm nhìn.
- Dấu khoảng lặng không tốn memory theo dòng và không làm chậm cuộn.
- Không thêm hàng vào view: số dòng, Match, Filter, Copy không đổi.

**Non-Goals:**

- Không gán Shortcut mặc định.
- Không vẽ dấu khoảng lặng ở Bottom View hay overview ruler.
- Không gập Continuation Line.

## Decisions

### 1. Next/Previous Bookmark dừng ở đầu mỗi đoạn

Một Bookmark có thể giữ nhiều dòng liền nhau. Lệnh dừng ở dòng đầu của mỗi đoạn dòng liền nhau có thanh Bookmark, không dừng ở từng dòng. "Đoạn" tính theo thanh ở Gutter, nên hai Bookmark chồng hay sát nhau là một điểm dừng. Mọi danh sách Bookmarks của Log Space đều được tính, vì Gutter vẽ chung.

Tìm trên danh sách dòng đã giữ của các Bookmark (đã có trong memory, đã sắp xếp), không quét file: tức thì, không cần chạy nền.

Cân nhắc khác: dừng ở từng dòng. Loại, vì Bookmark 40 dòng phải bấm 40 lần mới qua.

### 2. Next/Previous Break dừng ở dòng ngay sau Break

Break không phải hàng nên không thể là dòng hiện tại. Lệnh chọn dòng `n` mà `breaks` có khoá `n` (dòng đầu sau Break), và đưa nó lên sao cho Break nằm trong tầm nhìn phía trên. Tìm trên `Info.breaks` (BTreeMap), tức thì.

Lệnh chỉ hiện trong Command Palette khi tab đang xem là Live Log Space (tham số `on` của `c(...)`), theo quy tắc "chỉ hiện Command dùng được ở tab đang xem".

### 3. Hết mốc thì báo, không quay vòng

Giống `jump_marked`: status bar ghi "No Bookmark after this line" / "No Break before this line". Quay vòng trong log dễ gây nhầm thời gian.

### 4. Không gán Shortcut mặc định

Bốn lệnh có trong Keymap để người dùng tự gán. Lý do: các phím một chữ (M, H, B) đã dùng, và chưa có bằng chứng cặp phím nào hợp. Xem Open Questions.

### 5. Time Gap tính lúc vẽ, từ timestamp của Line Index

Khi vẽ hàng `n` có timestamp riêng, lấy timestamp của dòng có timestamp gần nhất phía trên trong view (bỏ qua Continuation Line, lùi tối đa một số dòng cố định, ví dụ 256, để chặn chi phí). Nếu hiệu vượt ngưỡng thì vẽ dấu. Không lưu gì theo dòng, phù hợp yêu cầu của `view-memory`.

Không vẽ khi:

- dòng là Continuation Line;
- có Break ngay phía trên dòng (Break đã giải thích khoảng trống);
- hiệu âm hoặc bằng 0 (hai file gộp có đồng hồ lệch);
- ngưỡng là 0.

Trong Log Space nhiều file, "dòng phía trên" là dòng phía trên trong timeline gộp, không phải trong cùng file: người dùng đọc cái đang thấy.

### 6. Cách vẽ: vạch mảnh ở mép trên của hàng, nhãn bắt đầu từ Gutter

Hàng giữ nguyên chiều cao. Một vạch 1px màu nhạt chạy ngang mép trên, và nhãn chữ nhỏ (10px, nền của view) đè lên vạch, bắt đầu trong Gutter. Gutter hẹp nên nhãn được phép tràn sang mép trên của ô TIMESTAMP.

Định dạng: dưới 60 giây "+12.4 s"; dưới 1 giờ "+3 m 20 s"; từ 1 giờ "+2 h 05 m"; từ 1 ngày "+1 d 4 h".

Cân nhắc khác: một dải riêng phía trên hàng, như Break. Loại, vì khoảng lặng xuất hiện dày hơn Break nhiều và sẽ đẩy nội dung xuống; ngoài ra dễ lẫn với Break.

### 7. Setting "Time Gap"

`def(SetPage::LogView, "timeGap", "Time Gap", "", "Mark a line that comes this long after the line before it. 0 turns it off.", Kind::Number { def: 5, unit: "s" }, true)`. Một giá trị cho cả app, áp dụng ngay như các Setting khác.

### 8. Click đặt dòng hiện tại; Static mở ở đầu

Cả hai đã là hành vi của code. Change này chỉ thêm requirement và test để giữ: click vào ô text (kể cả khi bắt đầu bôi chọn) vẫn đặt dòng hiện tại; Static Log Space mới mở có dòng 1 ở trên cùng, không có dòng hiện tại cho tới khi người dùng click hay nhảy.

## Risks / Trade-offs

- [Lùi tìm dòng có timestamp ở mỗi hàng đang vẽ làm chậm cuộn qua stack trace dài] → Giới hạn số dòng lùi; quá giới hạn thì không vẽ dấu cho hàng đó.
- [File có timestamp chỉ tới giây: mọi khoảng đều là bội của 1 s] → Ngưỡng mặc định 5 s vẫn có nghĩa; nhãn bỏ phần thập phân khi timestamp không có mili giây.
- [Log thưa (vài dòng mỗi phút) thì gần như dòng nào cũng có dấu] → Người dùng tăng ngưỡng hoặc đặt 0; mặc định 5 s hợp với log dày, là trường hợp cần dấu nhất.
- [Nhãn đè lên ô TIMESTAMP của hàng trên] → Nhãn nằm trên vạch ở mép, cao không quá khoảng hở giữa hai hàng ở mật độ comfortable; kiểm tra ở mật độ compact.
- [Bốn lệnh không có phím nên ít người thấy] → Có trong Command Palette; xem Open Questions.

## Open Questions

- ~~Có nên gán sẵn Shortcut cho Next/Previous Bookmark không, và cặp nào?~~ **Đã quyết: không gán.** Next/Previous Error là `cmd-e` / `cmd-shift-e`, Next/Previous Marker là `cmd-alt-down` / `cmd-alt-up`. Cặp cùng kiểu cho Bookmark sẽ là `cmd-b` / `cmd-shift-b`, nhưng `cmd-b` đã là Show or Hide Projects Sidebar và ⇧⌘B mở tab Bookmarks của Bottom View; cặp mũi tên còn lại (`cmd-alt-left/right`) dễ lẫn với lệnh của tab. Nên giữ quyết định 4: bốn lệnh không có Shortcut mặc định, người dùng tự gán ở trang Keymap.
- Overview ruler có nên vẽ vị trí các khoảng lặng lớn không? Để change sau nếu dấu trong view tỏ ra hữu ích.
