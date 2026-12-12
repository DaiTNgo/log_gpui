## Context

- Line Index giữ timestamp của từng dòng, nên đọc timestamp của một dòng bất kỳ không cần đọc lại text.
- `Ws.selected` là dòng hiện tại; `marks.lines` là Line Selection (danh sách chỉ số dòng đã sắp xếp).
- Inspector (`inspector.rs`) có `where_text` (file và số dòng), `path_text` và `body` (text của dòng, bôi được). Nó ở tab, split, nổi hoặc cửa sổ riêng.
- Status bar (`status_bar.rs`) đang ghi số dòng ("{} lines", "{} of {}"), Log Format, Follow.
- Tìm dòng theo điều kiện đã có mẫu ở `palette_ui::jump_marked`: chạy nền bằng `blocking`, đọc `f.parsed(at, CHUNK)` theo khối 4096 dòng.
- Break của Live Log Space: `live::Info.breaks`, map từ chỉ số dòng.
- Change `main-view-navigation` định nghĩa định dạng nhãn khoảng thời gian ("+12.4 s", "+3 m 20 s", …).

Người dùng đã chốt: Δt của vùng chọn ở status bar; các phép so theo dòng hiện tại ở Inspector; "cùng module" chỉ theo cột MODULE, thêm "cùng file" trong Log Space nhiều file; Live dùng "Since last Break"; tìm nền có giới hạn.

## Goals / Non-Goals

**Goals:**

- Trả lời "mất bao lâu" mà không phải trừ nhẩm, cho hai trường hợp: giữa các dòng đang chọn, và giữa dòng hiện tại với một mốc tự nhiên.
- Không tốn memory theo dòng; không làm chậm việc đổi dòng hiện tại.
- Con số nào cũng dẫn được tới dòng mà nó so.

**Non-Goals:**

- Không cho chọn cột để so.
- Không thêm cột thời gian tương đối vào Main View.
- Không đổi phần text của Inspector.

## Decisions

### 1. Δt của vùng chọn: sớm nhất tới muộn nhất, ở status bar

Với Line Selection từ hai dòng, lấy timestamp nhỏ nhất và lớn nhất trong các dòng được chọn (Continuation Line dùng Parent Line) và ghi "N lines · Δt …". Dùng min/max thay vì dòng đầu/dòng cuối để ⌘-click các dòng rời nhau, hoặc timeline gộp có đồng hồ lệch, vẫn cho số không âm.

Line Selection một dòng không ghi gì. Dòng không có timestamp nào trong vùng chọn thì chỉ ghi "N lines".

Vị trí: cạnh số dòng của status bar, thay chỗ đó trong lúc có vùng chọn, để status bar không dài thêm.

Cân nhắc khác: ghi trong Line Menu. Loại, vì phải mở menu mới thấy.

### 2. Dải Time nằm trên text của Inspector, tách khỏi text

Một khối nhỏ phía trên `body`, nền của chrome, mỗi phép so một dòng: nhãn bên trái, khoảng thời gian bên phải. Nó không nằm trong vùng text bôi được, nên "chọn hết rồi ⌘C" trong Inspector vẫn chỉ chép text của dòng (giữ requirement "Inspector luôn hiện đủ text").

Cân nhắc khác: một tab riêng "Time" trong Bottom View. Loại: thêm một phần nữa vào Bottom View vốn đã nhiều, cho ba bốn con số.

### 3. Bốn phép so, theo thứ tự cố định

| Nhãn | Mốc | Khi nào có |
|---|---|---|
| Since previous line | Dòng có timestamp gần nhất phía trên trong view | Luôn, trừ dòng đầu |
| Since previous `<giá trị>` line | Dòng gần nhất phía trên có cùng MODULE | Dòng có giá trị MODULE |
| Since previous line of this file | Dòng gần nhất phía trên cùng Source File | Log Space có từ hai file |
| Since first line / Since last Break | Dòng đầu của Log Space / dòng ngay sau Break gần nhất phía trên | Static / Live có Break phía trên |

Nhãn thứ hai ghi chính giá trị, ví dụ "Since previous DB line", để người dùng thấy nó so theo cái gì.

Live không có "Since first line": Remote File chỉ giữ Live Window nên dòng đầu trôi dần và con số đổi theo. "Since last Break" (từ lúc rotate, truncate hay kết nối lại) ổn định hơn và có nghĩa với log đang chạy. Live chưa có Break nào phía trên dòng thì không có dòng thứ tư.

### 4. Tính ngay hai phép, tìm nền hai phép

"Since previous line" và "Since first line / last Break" tính ngay từ Line Index và `Info.breaks`.

"Cùng MODULE" và "cùng file" phải lùi tìm. Chạy nền theo mẫu `jump_marked`, lùi theo khối, giới hạn 200 000 dòng. Trong lúc tìm, chỗ con số ghi "…". Quá giới hạn ghi "none nearby". Đổi dòng hiện tại trong lúc đang tìm thì bỏ kết quả cũ (so khớp bằng chỉ số dòng lúc bắt đầu).

Giới hạn là hằng số, không phải Setting: người dùng không cần chỉnh.

### 5. Mỗi dòng của dải bấm được

Bấm gọi `w.show_line(n)` với dòng mốc: dòng đó thành dòng hiện tại (và dải Time tính lại theo nó). Như vậy bấm "Since previous DB line" nhiều lần là đi ngược qua các dòng của module đó.

Dòng đang ghi "…" hay "none nearby" không bấm được.

### 6. Một hàm định dạng dùng chung

Cùng hàm với `time-gap-mark`, thêm một bậc cho khoảng dưới 1 giây ("12 ms", vì dải Time thường gặp khoảng rất ngắn): "12.4 s", "3 m 20 s", "2 h 05 m", "1 d 4 h"; một chữ số thập phân dưới 60 giây khi timestamp có phần nhỏ hơn giây. Dải Time ghi có dấu "+" như dấu khoảng lặng; status bar ghi "Δt" không có dấu. Khoảng âm (đồng hồ lệch giữa hai file) ghi với dấu "−" trong dải Time, không ẩn: ở đây người dùng đang hỏi đúng hai dòng đó.

## Risks / Trade-offs

- [Tìm nền mỗi lần đổi dòng hiện tại khi giữ phím ↓] → Chỉ bắt đầu tìm sau một khoảng trễ ngắn (ví dụ 120 ms) kể từ lần đổi cuối, và chỉ khi Inspector đang hiện.
- [Giá trị MODULE hiếm: luôn ra "none nearby"] → Chấp nhận; giới hạn 200 000 dòng đủ cho phần lớn trường hợp và giữ thời gian tìm ngắn.
- [Inspector thấp (tab của Bottom View) bị dải Time chiếm chỗ của text] → Dải cao tối đa bốn dòng nhỏ; text vẫn cuộn bên dưới.
- [Dòng hiện tại không có timestamp và không có Parent Line] → Dải Time không hiện.
- [Hai change cùng thêm hàm định dạng] → Change nào làm trước thì thêm, change sau dùng lại; ghi trong tasks.

## Open Questions

- Dải Time có nên thu gọn được (một mũi tên) cho người chỉ muốn đọc text? Đề xuất: chưa cần, xem phản hồi khi dùng.
