## Context

- `commands/dock.rs`: `row(w, set, c)` vẽ một lệnh; click gọi `run` khi có Live Log Space có Terminal, nếu không thì `edit`; nút ✎ gọi `edit`; tooltip "click runs it on <device>" / "no Live Log Space open: click edits". `row_menu`: Pin / Unpin, Edit, "Move to another Set…", Delete.
- `commands/mod.rs`: `target(w) = terminal::server(w)`; `live_open(w) = terminal::has_terminal(w)`; `why_not` (lệnh bị che, Set không dùng ở Project này, Set không chạy trên Device này); `run(w, c)` mở Terminal của Bottom View rồi `terminal::run_line(w, "/tên")`, hoặc gõ sẵn tên khi lệnh cần `<args>`; `edit` mở `Page::Command(name)`.
- `commands/tab.rs`: form (Name, Set, What it does, Script), nút "Run on <device>" (mờ kèm "No Live Log Space open: open one to run it"), menu More (Pinned above the prompt, Shortcut…, Make a copy, Delete).
- `terminal.rs`: `steps_of(w, line, depth)` trải một lệnh thành các bước (`Step::Note`, `Step::Built`, `Step::Shell`); `shell(w, d, cmd)` chạy một lệnh qua `device::remote().exec(&d, &cmd, …)` và ghi output vào console của Terminal; `fill` điền `{args}`, `{1}`…, biến có tên và Device Variable.
- Tab Device có hai view (Settings, Shell và Files), đổi bằng nút bánh răng; dòng Device: click mở Settings, double click mở Shell và kết nối.

Người dùng đã chốt: thống nhất với Device (click sửa, double click chạy; tab hai view); macro không liên quan tới Log Space; nhiều Device thì phải chọn; kết quả hiện ở màn của macro.

## Goals / Non-Goals

**Goals:**

- Viết, thử và chạy một macro mà không cần mở Log Space nào.
- Một cú bấm không bao giờ chạy lệnh trên một máy.
- Luôn biết lệnh chạy trên Device nào trước khi nó chạy.

**Non-Goals:**

- Không đổi cách Terminal của Log Space chạy lệnh.
- Không biến view kết quả thành shell tương tác: nó chỉ hiện kết quả của một lần chạy.

## Decisions

### 1. Click và double click trong mục Commands

`row`: một lần bấm gọi `edit` (mở Commands tab ở view sửa); hai lần bấm gọi `run_in_tab` (mở Commands tab ở view kết quả và chạy). Bỏ nút ✎. Tooltip của dòng: mô tả của lệnh, rồi "Click: edit · Double-click: run". Lệnh không chạy được ở đây (`why_not`) vẫn mở để sửa khi click; double click báo lý do ở status bar và không chạy.

`row_menu`: Pin / Unpin, "Move to another Set…", Delete. Bỏ "Edit".

Lệnh có sẵn của app (`Source::Built`): click mở để đọc như hiện tại; double click chạy nếu lệnh có nghĩa ngoài Terminal (xem mục 5).

### 2. Hai view của Commands tab

Trạng thái mỗi tab: `view: Edit | Result`. Một nút ở thanh trên của tab chuyển qua lại, cùng vị trí và cách hoạt động với nút bánh răng của tab Device: ở view sửa nó ghi "Result", ở view kết quả nó ghi "Edit". Tab mới mở bằng click ở view sửa; mở bằng double click ở view kết quả. Tab đang mở giữ view của nó khi người dùng chuyển tab khác rồi quay lại.

View sửa: form hiện có. Nút Run chuyển sang view kết quả rồi chạy.

View kết quả:

- Dòng đầu: `/tên`, Device ("on prod-2"), trạng thái (running, done · exit 0, failed · exit 1), nút Run again, nút Stop khi đang chạy.
- Thân: từng bước theo thứ tự, mỗi bước là dòng lệnh đã điền biến rồi output của nó, chữ đơn cách, cuộn được, bôi và chép được. Chuột phải: Copy, Copy all.
- Mỗi lần chạy thay kết quả của lần trước. Kết quả sống trong phiên, không lưu ra file.
- Chưa chạy lần nào: "Not run yet" kèm nút Run.

### 3. Chọn Device

Các Device chạy được cho một lệnh = mọi Device đã lưu mà loại kết nối được hỗ trợ, lọc theo "Runs on" của Command Set chứa lệnh (Set không giới hạn thì mọi Device).

| Số Device chạy được | Hành vi |
|---|---|
| 0 | Không chạy; view kết quả ghi lý do ("No Device to run on", hoặc Set chỉ chạy trên các Device không còn) |
| 1 | Chạy thẳng trên nó |
| ≥ 2 | Hiện danh sách "Run on" để chọn; Device đang kết nối đứng trên; Esc huỷ, không chạy |

Double click trong dock hỏi mỗi lần khi có từ hai Device: bước chọn cũng là bước xác nhận. Trong Commands tab, Device đã chọn được ghi ở dòng đầu của view kết quả; "Run again" và nút Run chạy lại trên Device đó không hỏi; bấm tên Device ở dòng đầu mở lại danh sách để đổi. Lựa chọn sống theo tab, trong phiên.

`target(w)` và `live_open(w)` không còn dùng cho khu quản lý. Log Space đang mở không ảnh hưởng tới việc chọn Device.

### 4. Kết nối rồi chạy

Device đã kết nối: chạy ngay qua `device::remote().exec`. Device chưa kết nối hoặc đang mất kết nối: gọi kết nối như `devices::connect`, view kết quả ghi "Connecting to <device>…"; Sign-in Prompt và câu hỏi host key hiện ngay trong view kết quả. Kết nối xong thì chạy; thất bại hay bị huỷ thì ghi lỗi và không chạy. Kết nối này không mở tab Device và không khởi Shell của nó.

### 5. Chạy các bước

Tách khỏi `terminal.rs` một hàm chạy `Vec<Step>` với nơi nhận kết quả trừu tượng (console của Terminal, hoặc view kết quả của tab). Điền biến như hiện có: Device Variable, `{device}`, `{user}` lấy từ Device đã chọn.

- Lệnh cần tham số (`args` bắt đầu bằng `<`): trước khi chạy, view kết quả hiện một ô nhập với nhãn là tên tham số; Enter chạy, Esc huỷ. Giá trị gần nhất được giữ cho "Run again".
- Bước là lệnh có sẵn chỉ có nghĩa trong Terminal của Log Space (`/bookmark`, `/clear`): bỏ qua, ghi một dòng ghi chú "Skipped /bookmark: only in a Log Space's Terminal".
- Không báo "N new lines": không có Log Space nào để đếm.
- Một bước lỗi thì dừng các bước sau, như hiện có.

### 6. Terminal của Log Space

Không đổi: `/tên`, chip đã ghim và Shortcut của lệnh chạy trong Terminal của Live Log Space đang hiện, trên Device của nó. Shortcut của một lệnh khi không có Terminal: mở Commands tab của lệnh ở view kết quả và chạy như double click (thay cho việc không làm gì).

## Risks / Trade-offs

- [Người quen click để chạy] → Tooltip ghi rõ hai thao tác; hành vi giống dòng Device ngay bên trên trong cùng dock.
- [Kết nối ngầm tới một Device từ tab macro mà không thấy tab Device] → View kết quả ghi rõ "Connecting to …" và kết quả; chấm trạng thái của Device trong dock Devices đổi theo.
- [Hỏi Device mỗi lần double click gây phiền khi có nhiều Device] → Chỉ ở dock; trong tab, "Run again" không hỏi. Đây là lựa chọn có chủ đích để không chạy nhầm máy.
- [Hai nơi chạy lệnh có thể lệch hành vi] → Dùng chung một hàm chạy các bước.

## Open Questions

- Kết nối do tab macro mở có nên tự đóng khi tab macro đóng và không còn gì dùng Device đó không? Đề xuất: có, theo `devices::release`.
