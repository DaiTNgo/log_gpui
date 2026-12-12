## Context

`terminal.rs`:

- Console của app: `/` chạy Terminal Command, `!` chạy lệnh shell trên Device của Live Log Space đang hiện (`server(w) -> Option<Device>`, `device::Remote::exec`).
- Sau mỗi lệnh, `caused(w, sp, rows, on, what)` ghi "ran on prod-2 · 10:07:10 · 12 new lines in api-prod"; `rows` là các dòng lệnh gây ra. `/bookmark` giữ các dòng đó.
- `Growth`: Static Log Space dùng `StaticOf` (luôn 0 dòng mới), tức Terminal đang hiện cả ở Static.
- `pins_row`: chip "Pinned commands"; chuột phải bỏ ghim ngay (dòng ~1232). "Manage commands…" / nút mở Commands dock.
- Prompt: placeholder "/ commands · ! shell · ↑ history"; `history: Signal<Vec<String>>` trong phiên; ↑ ↓ khi danh sách `/` rỗng.
- `/clear` (⌃L) xoá console.

`bottom.rs`: Terminal là một trong bốn `KINDS`, có chỗ đặt nhớ cho cả app.

## Goals / Non-Goals

**Goals:**

- Terminal chỉ xuất hiện ở nơi nó chạy được lệnh.
- Từ một lệnh tới các dòng log nó gây ra bằng một cú bấm.
- Không chạy nhầm máy, không mất chip do bấm nhầm.

**Non-Goals:**

- Không biến Terminal thành shell tương tác.
- Không lưu lịch sử lệnh ra đĩa.

## Decisions

### 1. Điều kiện có Terminal

Log Space có Terminal khi nó là Live Log Space và `live::device_of(w, id)` trả về một Device (đọc Remote File hoặc Remote Command trên Device đó). Không dùng `server(w)` cho điều kiện này: với Log Space không có Device của riêng nó, `server(w)` hiện rơi về Device đầu tiên đang kết nối, nên luôn trả về một Device khi có Device nào đó. Nhánh rơi về đó bị bỏ: lệnh chỉ chạy trên Device của Log Space. Điều kiện là một hàm `has_terminal(w)` dùng chung cho: hàng tab, bố cục split, ⌃`, các lệnh "Terminal: …" và "Move Terminal to…" trong Command Palette.

Khi Log Space đang hiện không có Terminal:

- Hàng tab không có tab Terminal.
- Nếu Terminal đang ở Left / Right: nửa đó không vẽ, nhóm tab chiếm hết Bottom View. `Layout.places` không đổi, nên quay lại Log Space có Terminal thì nó trở về.
- Nếu tab đang mở của Bottom View là Terminal: hiện Focus Tab thay.
- Nếu Terminal đang ở cửa sổ riêng: cửa sổ ở lại và ghi "This Log Space has no Device to run commands on".
- Shortcut của một Terminal Command (`terminal./<name>`) không làm gì và status bar báo cùng câu đó.

Bỏ `StaticOf` nếu sau thay đổi không còn nơi dùng.

Console (các dòng đã chạy) thuộc về từng Log Space như hiện tại; change này không đổi.

### 2. "N new lines" bấm được

Trong dòng kết quả, phần "N new lines in <space>" là một liên kết khi N > 0: bấm gọi `w.show_line(rows[0])` (dòng đầu tiên lệnh gây ra). Nếu dòng đó đã rời Live Window: tới dòng đầu tiên còn được giữ trong `rows`; không còn dòng nào thì status bar báo "Those lines are no longer held". "0 new lines" không bấm được. Nếu Log Space trong dòng kết quả không phải Log Space đang hiện, bấm chuyển sang tab của nó trước.

### 3. Menu của chip

Bấm trái giữ nguyên (chạy, hoặc điền tên vào prompt khi lệnh cần tham số). Chuột phải mở menu:

- Run
- Edit… (mở Commands dock ở lệnh đó; lệnh có sẵn của app thì mục này mờ)
- Unpin

### 4. Tên Device ở prompt

Trước ô nhập ghi tên Device và dấu nhắc: "prod-2 ›". Tên lấy từ Device của Log Space (`live::device_of`); dài quá 24 ký tự thì cắt giữa. Khi Device đang mất kết nối, tên ghi mờ kèm "(offline)", và Enter trên một lệnh `!` báo lỗi như hiện tại. Placeholder giữ nguyên.

### 5. Menu của vùng kết quả

Chuột phải trong vùng kết quả: "Copy" (chỉ khi đang bôi text), "Copy all" (mọi dòng của console, kể cả dòng lệnh và dòng kết quả), "Clear" (như `/clear`). Giống menu của tab Shell của Device.

### 6. Lịch sử dòng đã gõ

Giữ như hiện tại: trong bộ nhớ, theo phiên, không ghi file. Ghi thành requirement để không ai nối nó vào `history.tsv` của `search-and-find-history`: lệnh shell có thể chứa mật khẩu hay token.

## Risks / Trade-offs

- [Người dùng Terminal ở Static để chạy `/launch` hay lệnh local mất tab] → `!` vốn cần Device; `/launch` cũng chạy trên Device. Không có việc nào chạy được ở Static.
- [Nửa split xuất hiện rồi biến mất khi chuyển tab Log Space] → Chỉ xảy ra với người đặt Terminal ở Left / Right; đổi lại là không có khung trống.
- [Tên Device dài làm hẹp ô nhập] → Cắt giữa ở 24 ký tự.

## Open Questions

- Live Log Space theo dõi file của nhiều Device (nếu có): prompt ghi Device nào? Hiện `server(w)` trả về một Device; giữ theo hàm đó.
