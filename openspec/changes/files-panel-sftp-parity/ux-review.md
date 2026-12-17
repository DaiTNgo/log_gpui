# Device Files: UX từng phần để review

Mô tả hành vi **đang có trong code** (`crates/log_nsh/src/devices/files.rs`, `mod.rs`, `xfer.rs`) sau change `files-panel-sftp-parity`. Mỗi phần có sơ đồ và mục **Cần bạn xem**: những chỗ tôi tự quyết, hoặc chưa chắc là đúng ý bạn.

> **Đã chốt (2026-12-17):** các đề xuất trả lời phần "Cần bạn xem" đã được ghi vào change này: proposal mục C, design Decision 13, specs, và tasks nhóm 7c. Tree (phần 13) chưa làm.

Danh sách hiện vẫn **phẳng** (một thư mục mỗi lần), chưa phải tree mở tại chỗ. Phần 13 ghi lại cách tree sẽ hoạt động nếu thêm sau.

---

## 1. Bố cục panel

Từ trên xuống. Các hộp ở giữa chỉ hiện khi cần, và đẩy danh sách xuống.

```mermaid
flowchart TB
    TB["Toolbar: Upload · Download · New folder · New file · Delete | Open in Shell · Follow Shell folder · Refresh"]
    PR["Path row: Up · Home · ô đường dẫn · Filter toggle"]
    HINT["Một dòng gợi ý: ô đường dẫn làm gì, hoặc glob đang làm gì"]
    BOX["Hộp tạm thời, mỗi lúc thường chỉ một: New folder · New file · Rename · Delete? · Deleting… · Name taken · Permissions"]
    FIL["Filter row, khi bật"]
    HEAD["Header: Name · Permissions · Owner · Size · Modified · Columns"]
    LIST["Danh sách các dòng: thả file từ máy vào đây để upload"]
    SEL["Thanh chọn: N selected · Clear | Open a copy · Follow N files"]
    TB --> PR --> HINT --> BOX --> FIL --> HEAD --> LIST --> SEL
```

Cạnh Files còn có panel **Transfers** (nút ở footer của dock, có chấm khi đang chạy, và chip "↑↓ N transfers" trên status bar khi Transfers không hiện).

**Cần bạn xem**
- Hộp hỏi (Delete, trùng tên, Permissions) nằm trong panel, không phải dialog nổi. Ưu: không che Shell. Nhược: làm danh sách nhảy xuống. Bạn muốn giữ, hay dùng dialog nổi như MobaXterm?
- Toolbar chỉ có icon (tooltip ghi tên). Có cần chữ cho Upload và Download không?

---

## 2. Selection và con trỏ dòng

Hai thứ tách nhau:
- **Selection** (nền màu nhấn): những dòng mà lệnh sẽ nhắm tới, file lẫn thư mục.
- **Con trỏ dòng** (viền trái): dòng mà bàn phím đang đứng.
- **Anchor**: điểm bắt đầu của Shift-click và Shift+↑↓.

```mermaid
stateDiagram-v2
    state "Không chọn gì" as NoSel
    state "Chọn 1 dòng" as One
    state "Chọn nhiều dòng" as Many

    [*] --> NoSel
    NoSel --> One: click, hoặc ↑↓
    One --> One: click dòng khác, hoặc ↑↓
    One --> Many: Cmd-click, Shift-click, Shift+↑↓, ⌘A
    Many --> One: click không phím bổ trợ
    Many --> Many: Cmd-click, Space
    Many --> One: chuột phải vào dòng ngoài selection
    One --> NoSel: Esc, Clear, Space trên dòng đó
    Many --> NoSel: Esc, Clear
    One --> NoSel: chuyển thư mục
    Many --> NoSel: chuyển thư mục
```

- Chọn không đọc gì qua mạng, nên ↑↓ vừa di con trỏ vừa chọn (giống Explorer và Finder).
- Gõ đầy đủ đường dẫn một file vào ô đường dẫn thì file đó được chọn.
- Glob trong ô đường dẫn tạo một selection riêng (mọi file khớp); file không khớp bị làm mờ.

**Cần bạn xem**
- Chuyển thư mục thì **mất selection**. Đó là chuẩn, nhưng nghĩa là không chọn được file ở hai thư mục rồi Follow cùng lúc (phải dùng glob). Chấp nhận được không?
- Space trên dòng đang là selection duy nhất thì bỏ chọn nó (về "không chọn gì"). Hay Space nên luôn giữ ít nhất một dòng?

---

## 3. Chuột trên một dòng

```mermaid
flowchart TD
    P["Nhấn chuột trên một dòng"] --> R{"Chuột phải?"}
    R -- có --> IN{"Dòng đang trong selection?"}
    IN -- có --> M1["Mở menu cho cả selection"]
    IN -- không --> M2["Chọn riêng dòng này, rồi mở menu của nó"]
    R -- không --> D{"Double-click, không phím bổ trợ?"}
    D -- có --> K{"Thư mục hay file?"}
    K -- thư mục --> OPEN["Vào thư mục"]
    K -- "file nén .gz .zip ..." --> COPY["Open a copy"]
    K -- file --> FOL["Follow riêng file này trong Live Log Space mới"]
    D -- không --> S{"Phím bổ trợ?"}
    S -- Shift --> RANGE["Chọn khoảng từ anchor tới dòng này"]
    S -- "Cmd trên Mac, Ctrl trên Windows" --> TOG["Thêm hoặc bỏ dòng này"]
    S -- không --> ONLY["Chỉ chọn dòng này"]
```

- Nút **⋯** ở cuối dòng làm đúng như chuột phải.
- Double-click chỉ tác động lên **dòng được click**, không lên cả selection.

**Cần bạn xem**
- Double-click file = **Follow** (đọc liên tục, tạo Live Log Space mới). MobaXterm thì mở bằng editor. Có nên là "Open a copy" (đọc một lần) thay vì Follow, hay cho chọn trong Settings như WinSCP?
- Follow từ double-click luôn tạo **Live Log Space mới** và nhảy sang đó. Có nên thêm vào Live Log Space đang mở của Device này nếu đã có?
- Menu chuột phải hiện ở chỗ nút ⋯ của dòng, không hiện tại con trỏ chuột. Có cần hiện tại con trỏ không?

---

## 4. Menu của dòng (chuột phải hoặc ⋯)

```mermaid
flowchart LR
    subgraph Folder["Thư mục"]
        F1["Open"] --> F2["Open in Shell, chỉ SSH"] --> F3["Upload here…"] --> F4["Upload a folder here…"]
        F4 --> F5["Pick every log in it: *.log"] --> F6["Download"] --> F7["Download to…"] --> F8["Copy path"] --> F9["Rename… F2"]
    end
    subgraph File["File"]
        G1["Follow in a Log Space, hoặc Follow N files"] --> G2["Open a copy, hoặc Open N as copies"]
        G2 --> G3["Download"] --> G4["Download to…"] --> G5["Copy path"] --> G6["Rename… F2"]
    end
    Folder --> C["Permissions…, chỉ SSH"]
    File --> C
    C --> X["Delete…, màu đỏ"]
```

- Các lệnh nhắm tới **cả selection** nếu dòng nằm trong đó, ngược lại chỉ dòng đó.
- Follow bỏ qua file nén và thư mục; Open a copy bỏ qua thư mục.
- Rename và Copy path luôn chỉ cho dòng của menu.

**Cần bạn xem**
- Menu của một **thư mục** không có Follow. Có nên có "Follow *.log in it" (Follow liên tục theo glob, tự nhận file mới) thay cho "Pick every log in it" (chỉ điền glob vào ô đường dẫn)?
- Thiếu so với MobaXterm: "Open with…" (editor ngoài), "Properties" (kích thước cả thư mục), middle-click dán đường dẫn vào Shell. Cái nào bạn cần?

---

## 5. Bàn phím

Chỉ có tác dụng khi **danh sách là thứ được nhấn gần nhất**. Gõ vào Shell, ô đường dẫn hay ô Filter thì phím thuộc về ô đó.

```mermaid
flowchart LR
    subgraph Move["Di chuyển và chọn"]
        K1["↑ ↓: di con trỏ và chọn"]
        K2["Shift+↑ ↓: chọn rộng ra từ anchor"]
        K3["Space: thêm hoặc bỏ dòng dưới con trỏ"]
        K4["⌘A: chọn mọi dòng đang hiện"]
        K5["Esc: bỏ chọn"]
    end
    subgraph Act["Hành động"]
        A1["Enter, ⌘↓: lệnh mặc định"]
        A2["Backspace, ⌘↑: lên thư mục cha"]
        A3["Delete, ⌘⌫: hỏi xoá"]
        A4["F2: đổi tên dòng dưới con trỏ"]
        A5["⌘C: copy đường dẫn các dòng đã chọn"]
        A6["⌘F: mở Filter"]
    end
```

Lệnh mặc định của Enter:

```mermaid
flowchart TD
    E["Enter"] --> Q{"Selection là đúng một thư mục?"}
    Q -- có --> O["Vào thư mục đó"]
    Q -- không --> F["Follow các file đã chọn; file nén thì Open a copy; thư mục bị bỏ qua"]
```

**Cần bạn xem**
- Trên Mac, Return = mở (không đổi tên như Finder), đổi tên bằng F2. Đồng ý không?
- Chưa có: gõ chữ cái đầu để nhảy tới dòng (type-ahead), F5 để Refresh, Home/End, PageUp/PageDown. Thêm không?
- ⌘O không dùng ở đây vì là phím Open của cả app.

---

## 6. Ô đường dẫn, Up, Home

```mermaid
flowchart TD
    T["Gõ vào ô đường dẫn"] --> W{"Gõ gì?"}
    W -- "thư mục, kết thúc bằng /" --> L["Liệt kê thư mục đó ngay khi gõ"]
    W -- "glob, ví dụ /var/log/api/*.log" --> G["Liệt kê thư mục, chọn mọi file khớp, làm mờ file không khớp; dòng gợi ý đổi"]
    W -- "đường dẫn một file" --> E{"Nhấn Enter?"}
    E -- có --> S["Vào thư mục chứa file và chọn file đó"]
    E -- không --> N["Chưa làm gì"]
    UP["Up"] --> P["Thư mục cha; tắt ở /"]
    HO["Home"] --> H["Thư mục home trên server; nếu Device không cho biết thì về Default Logs"]
```

**Cần bạn xem**
- Gõ thư mục thì liệt kê ngay khi gõ, không chờ Enter. Trên mạng chậm có thể gây nhiều lần list. Có nên chờ Enter?
- Chưa có breadcrumb (bấm từng đoạn của đường dẫn để nhảy). MobaXterm cũng không có. Thêm không?

---

## 7. Filter, sort và cột

```mermaid
flowchart LR
    FT["Nút Filter hoặc ⌘F"] --> FI["Ô Filter: chỉ hiện tên có chứa chuỗi, không phân biệt hoa thường"]
    FI --> FE["Esc hoặc nút X: đóng Filter"]
    FI --> FN["Không còn dòng nào: ghi No names contain …"]
    SH["Bấm tên cột"] --> S1["Sort theo cột đó, tăng dần"]
    S1 --> S2["Bấm lần nữa: giảm dần"]
    S2 --> S3["Thư mục luôn ở trên"]
    CM["Nút Columns ở header"] --> C1["Bật hoặc tắt Permissions, Owner"]
```

- Filter không đổi selection và không đổi ô đường dẫn; chuyển thư mục thì Filter tự đóng.
- Sort và cột được lưu, dùng chung cho mọi Device.

**Cần bạn xem**
- Filter khác glob: Filter chỉ để tìm bằng mắt, glob để chọn file đọc. Hai ô riêng có gây rối không?
- Cột Permissions hiện dạng `-rw-r--r--`. Có muốn dạng octal `644` cho gọn?

---

## 8. Upload và trùng tên

Lối vào: nút Upload (hộp chọn file; trên Mac chọn được cả thư mục), "Upload here…" và "Upload a folder here…" trong menu thư mục, hoặc thả file và thư mục từ máy lên danh sách.

```mermaid
flowchart TD
    U["Chọn hoặc thả file và thư mục"] --> PL["Lập kế hoạch: đi qua cây local, tạo thư mục còn thiếu trên server"]
    PL --> C{"Tên đã có trên server?"}
    C -- không --> Q["Vào hàng đợi Transfers"]
    C -- "thư mục trùng" --> MG["Gộp vào thư mục đó, không hỏi"]
    MG --> C2{"File bên trong trùng?"}
    C2 -- không --> Q
    C2 -- có --> ASK
    C -- "file trùng" --> ASK["Hộp hỏi: file đã có trong thư mục"]
    ASK --> O["Overwrite"] --> Q
    ASK --> SK["Skip: bỏ file đó"]
    ASK --> KB["Keep both: đổi thành name (1).ext"] --> Q
    ASK -.->|Apply to all N| ALL["Dùng câu trả lời cho mọi file còn trùng"]
```

- File không trùng vẫn chạy trong lúc hộp đang hỏi.

**Cần bạn xem**
- Thư mục trùng thì gộp mà không hỏi (MobaXterm cũng vậy). Có muốn hỏi một lần cho thư mục không?
- Keep both đặt tên `name (1).ext`. Có muốn kiểu khác, ví dụ thêm giờ: `name-20261217-1530.ext`?

---

## 9. Download

```mermaid
flowchart TD
    D["Download: nút toolbar hoặc menu"] --> W1{"Thư mục hay file?"}
    W1 -- file --> A["Lưu vào Download folder; trùng tên thì tự đặt: prod-2-app.log, rồi prod-2-app.log-2; không hỏi"]
    W1 -- thư mục --> B["Tải cả cây vào Download folder, dưới một tên còn trống: logs, rồi logs (1)"]
    DT["Download to…: menu"] --> PK["Chọn thư mục trên máy"] --> C{"Tên đã có ở đó?"}
    C -- không --> Q["Vào hàng đợi"]
    C -- có --> ASK["Hộp hỏi như upload: Overwrite, Skip, Keep both"]
```

- Download folder đặt trong Settings › Live & remote › Devices (mặc định `~/Downloads`).
- Kéo dòng ra Finder hoặc Explorer **chưa làm được**: nsh chưa cho kéo file ra ngoài app.

**Cần bạn xem**
- Download nhanh không bao giờ hỏi, còn Download to… thì hỏi. Có nhất quán đủ không?
- Download nhanh đặt tên theo quy tắc sẵn có của app: giữ tên gốc (`app.log`); đã có thì thêm tên Device ở đầu (`prod-2-app.log`); vẫn trùng thì thêm số (`prod-2-app.log-2`). Còn Keep both (khi upload hay Download to…) đặt `app (1).log`. Hai kiểu khác nhau: có nên thống nhất?

---

## 10. Hàng đợi Transfers

Mỗi Device chạy tối đa 4 file cùng lúc, còn lại chờ. Một thư mục là **một dòng**, ghi tiến độ theo file và theo byte.

```mermaid
stateDiagram-v2
    state "Waiting" as W
    state "Đang chạy: 42% · 3/10 files · 1.2/2.9 MB · 800 KB/s" as R
    state "Uploaded hoặc Saved" as OK
    state "Failed: lý do, hoặc 2 of 10 files failed" as F
    state "Cancelled · 3/10 files" as C

    [*] --> W: thêm vào hàng đợi
    W --> R: có chỗ trong 4 file
    R --> OK: xong hết
    R --> F: có file lỗi
    W --> C: Cancel
    R --> C: Cancel, file đang dở bị bỏ
    OK --> [*]: Clear
    F --> [*]: Clear
    C --> [*]: Clear
```

- File đã chép xong trước khi Cancel thì vẫn giữ; file upload dở bị xoá trên server.
- Dòng thư mục cập nhật tối đa khoảng 10 lần mỗi giây.

**Cần bạn xem**
- Chưa có Retry cho dòng Failed, và chưa có Pause. Cần không?
- 4 file cùng lúc là cố định. Có cần đặt được trong Settings?

---

## 11. Delete và Permissions

```mermaid
flowchart TD
    DEL["Delete…, phím Delete, nút toolbar"] --> CNT["Đếm trước nội dung thư mục"]
    CNT --> ASK["Delete old/ (2 files, 1 folder) from prod-2? It cannot be undone."]
    ASK -- Cancel --> X["Không làm gì"]
    ASK -- Delete --> RUN["Xoá file trước, rồi thư mục từ trong ra; hiện Deleting… 12/40 và nút Stop"]
    RUN --> RES{"Có mục không xoá được?"}
    RES -- không --> DONE["Danh sách làm mới"]
    RES -- có --> NOTE["Báo: N items not deleted: lý do đầu tiên"]

    PER["Permissions…, chỉ SSH"] --> BOX["Lưới Read, Write, Execute cho Owner, Group, Others và ô Octal, hai bên đi cùng nhau"]
    BOX --> DEEP["Với thư mục: Apply to everything inside"]
    BOX --> AP["Apply: đặt cùng một mode cho mọi dòng của menu"]
```

**Cần bạn xem**
- Xoá là xoá hẳn, không có thùng rác. Server không có trash nên không làm được, chỉ có hộp hỏi. Đủ an toàn chưa?
- "Apply to everything inside" đặt **cùng một mode** cho cả file lẫn thư mục (ví dụ 755 làm mọi file thành chạy được). Có muốn tách mode file và mode thư mục như WinSCP (thêm X: chỉ thư mục mới có execute)?

---

## 12. Tạo mới, đổi tên, và liên kết với Shell

```mermaid
flowchart TD
    NF["New folder hoặc New file"] --> NI["Ô tên hiện dưới path row, có focus sẵn"]
    NI -- Enter --> MK["Tạo; tên đã có thì báo already exists, không ghi đè"]
    NI -- Cancel --> NX["Đóng"]
    RN["Rename… hoặc F2"] --> RI["Ô tên, tên cũ được chọn sẵn"]
    RI -- Enter --> RD["Đổi tên; tên đã có thì báo, không ghi đè"]
    RI -- Esc --> RX["Giữ nguyên"]
    OS["Open in Shell: toolbar hoặc menu thư mục"] --> CD["Gõ cd vào Shell như người dùng gõ, rồi focus Shell"]
    FC["Follow Shell folder: nút bật tắt"] --> FS["Khi Shell cd sang đâu, Files đi theo; không theo chiều ngược lại"]
```

**Cần bạn xem**
- Ô tên mới (New folder, New file) chỉ đóng bằng nút Cancel, chưa nhận Esc như ô Rename. Nên thêm Esc không?
- Đổi tên ở một ô phía trên danh sách, không sửa ngay trên dòng như Explorer. Có cần sửa trên dòng không?
- Follow Shell folder: MobaXterm bật mặc định từ v25.2. Bạn muốn bật mặc định không?

---

## 13. Nếu sau này thêm tree (chưa làm)

Báo cáo khuyên chưa thêm. Đây là cách nó sẽ hoạt động nếu thêm, để bạn quyết.

```mermaid
flowchart TD
    CH["Click chevron ▸ hoặc phím →"] --> EX["Mở thư mục tại chỗ, các dòng con thụt vào"]
    CO["Click chevron ▾ hoặc phím ←"] --> CL["Đóng lại"]
    LEFT["← trên dòng con đã đóng"] --> PAR["Nhảy về dòng cha"]
    NAME["Click tên thư mục"] --> SEL["Chỉ chọn, như hiện nay"]
    DBL["Double-click thư mục"] --> INTO["Vào thư mục: đổi gốc của tree, như hiện nay"]
    ALT["Option-click chevron, hoặc *"] --> ALL["Mở mọi thư mục con"]
```

- Ưu: chọn file ở nhiều thư mục trong một selection rồi Follow cùng lúc.
- Nhược: mỗi lần mở là một lần list qua mạng; tính năng Follow Shell folder và ô đường dẫn khó hiểu hơn khi có nhiều thư mục mở cùng lúc.

**Cần bạn xem**
- Có cần tree không, hay glob và "Follow *.log in it" là đủ?
