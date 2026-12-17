# Device Files: UX từng phần để review

Mô tả hành vi **đang có trong code** (`crates/log_nsh/src/devices/files.rs`, `mod.rs`, `xfer.rs`) sau change `files-panel-sftp-parity`, tính tới nhóm 7d (review lần hai), cùng Edit… của change `files-edit-in-editor`. Mỗi phần có sơ đồ, mục **Đã chốt** ghi các câu hỏi của lần review trước đã được trả lời thế nào, và mục **Còn mở** cho những gì chưa quyết.

Danh sách vẫn **phẳng** (mỗi lần một thư mục), chưa phải tree mở tại chỗ. Phần 13 ghi lại cách tree sẽ hoạt động nếu sau này thêm.

---

## 1. Bố cục panel

Từ trên xuống:

```mermaid
flowchart TB
    TB["Toolbar: Upload và Download có chữ · icon New folder, New file, Delete | Open in Shell · Follow Shell folder · Refresh"]
    PR["Path row: Back · Forward · Up · Home · breadcrumb hoặc ô đường dẫn · 🔍, hoặc ô Filter ngay tại chỗ"]
    HINT["Một dòng cao cố định: Deleting… N/M · Stop, hoặc Waiting for *.log in … · Cancel, nếu không thì gợi ý"]
    HEAD["Header: Name · Permissions · Owner · Size · Modified · Columns"]
    LIST["Danh sách: thả file từ máy vào đây để upload; dòng đang đổi tên hoặc tạo mới là một ô chữ"]
    SEL["Thanh chọn: N selected · Clear | Open a copy · Follow N files"]
    TB --> PR --> HINT --> HEAD --> LIST --> SEL
```

Delete? và trùng tên là **dialog nổi giữa panel Files** (phần 11). Chúng không đẩy danh sách xuống.

Cạnh Files có panel **Transfers**: mở bằng nút ở footer của dock, nút có chấm khi đang chạy. Khi Transfers không hiện, status bar có chip "↑↓ N transfers".

**Đã chốt**
- Hộp hỏi thành dialog nổi; Shell bên cạnh vẫn dùng được.
- Ô tên phía trên danh sách đã bỏ: Rename, New folder và New file sửa ngay trên dòng.
- Upload và Download có icon kèm chữ; các nút khác vẫn là icon có tooltip.
- Không có dòng nào chèn vào phía trên danh sách: ô Filter mở trong dòng đường dẫn, còn Deleting… và Waiting for *.log hiện trong dòng gợi ý cao cố định. Danh sách không nhảy (có test đo vị trí).
- Giữ hai ô riêng: ô đường dẫn (glob, để chọn file đọc) và ô Filter (để tìm bằng mắt).

---

## 2. Selection và con trỏ dòng

Ba thứ tách nhau:
- **Selection** (nền màu nhấn): những dòng mà lệnh sẽ nhắm tới, gồm cả file lẫn thư mục.
- **Con trỏ dòng** (viền trái): dòng mà bàn phím đang đứng. Danh sách tự cuộn tới con trỏ khi nó đổi.
- **Anchor**: điểm bắt đầu của Shift-click và Shift+↑↓.

```mermaid
stateDiagram-v2
    state "Không chọn gì" as NoSel
    state "Chọn 1 dòng" as One
    state "Chọn nhiều dòng" as Many

    [*] --> NoSel
    NoSel --> One: click, ↑↓, Home, End, gõ chữ
    One --> One: click dòng khác, ↑↓, gõ chữ
    One --> Many: Cmd-click, Shift-click, Shift+↑↓, ⌘A
    Many --> One: click không phím bổ trợ
    Many --> Many: Cmd-click, ⌘Space, ⌥Space
    Many --> One: chuột phải vào dòng ngoài selection
    One --> NoSel: Esc, Clear, click chỗ trống, ⌘Space trên dòng đó
    Many --> NoSel: Esc, Clear, click chỗ trống
    One --> NoSel: chuyển thư mục
    Many --> NoSel: chuyển thư mục
    NoSel --> One: lên thư mục cha, Back, Forward chọn sẵn thư mục vừa rời
```

- Chọn không đọc gì qua mạng, nên ↑↓ vừa di con trỏ vừa chọn, giống Explorer và Finder.
- Gõ đầy đủ đường dẫn một file vào ô đường dẫn rồi Enter thì file đó được chọn.
- Glob trong ô đường dẫn tạo một selection riêng (mọi file khớp); file không khớp bị làm mờ.
- Tạo hoặc đổi tên xong thì dòng đó được chọn.

**Đã chốt**
- Chuyển thư mục thì mất selection, như các file manager khác. Muốn đọc file ở nhiều thư mục thì dùng glob.
- Space trơn không làm gì; ⌘Space (Ctrl+Space ngoài Mac) thêm hoặc bỏ dòng dưới con trỏ.
- Trên Mac có thêm ⌥Space, vì Spotlight thường giữ ⌘Space. Không dùng Ctrl+Space trên Mac: macOS dùng nó để đổi bộ gõ.

---

## 3. Chuột trên một dòng và chỗ trống

```mermaid
flowchart TD
    P["Nhấn chuột"] --> WH{"Trên một dòng?"}
    WH -- "không, chỗ trống" --> ER{"Chuột phải?"}
    ER -- có --> DM["Menu của thư mục đang xem, tại con trỏ; selection giữ nguyên"]
    ER -- không --> CLR["Bỏ selection"]
    WH -- có --> R{"Chuột phải?"}
    R -- có --> IN{"Dòng đang trong selection?"}
    IN -- có --> M1["Menu cho cả selection, tại con trỏ"]
    IN -- không --> M2["Chọn riêng dòng này, rồi mở menu của nó tại con trỏ"]
    R -- không --> D{"Double-click, không phím bổ trợ?"}
    D -- có --> K{"Thư mục hay file?"}
    K -- thư mục --> OPEN["Vào thư mục"]
    K -- file --> SSH{"Device SSH, file không nén?"}
    SSH -- có --> EDIT["Edit…: mở bằng editor của máy, lưu là upload"]
    SSH -- không --> COPY["Open a copy riêng file này: Static Log Space"]
    D -- không --> S{"Phím bổ trợ?"}
    S -- Shift --> RANGE["Chọn khoảng từ anchor tới dòng này"]
    S -- "Cmd trên Mac, Ctrl trên Windows" --> TOG["Thêm hoặc bỏ dòng này"]
    S -- không --> ONLY["Chỉ chọn dòng này"]
```

- Nút **⋯** ở cuối dòng mở cùng menu đó, nhưng hiện ngay dưới nút.
- Double-click chỉ tác động lên **dòng được click**, không lên cả selection.
- Follow không còn đi qua double-click. Muốn Follow thì dùng nút trên thanh chọn hoặc menu.
- File lớn hơn giới hạn của Edit… thì hỏi trước: Open a copy, hoặc Edit anyway.

**Đã chốt**
- Double-click file không Follow: Device SSH thì Edit…, còn lại Open a copy.
- Menu chuột phải hiện tại con trỏ.
- Có menu chỗ trống, và click chỗ trống thì bỏ chọn.
- Follow vào đâu là một setting, "Follow from Files" (phần 4).

---

## 4. Các menu

Mục mặc định, tức lệnh của double-click, đứng đầu và in đậm.

```mermaid
flowchart LR
    subgraph Folder["Menu thư mục"]
        F1["Open, in đậm"] --> F2["Open in Shell, chỉ SSH"] --> F3["Follow logs in it: *.log"]
        F3 --> F4["Upload here…"] --> F5["Upload a folder here…"]
        F5 --> F6["Download"] --> F7["Download to…"] --> F8["Copy path"] --> F9["Rename… F2"]
    end
    subgraph File["Menu file"]
        G0["Edit…, in đậm, chỉ SSH"] --> G1["Open a copy, in đậm khi không có Edit…; hoặc Open N as copies"] --> G2["Follow in a Log Space, hoặc Follow N files"]
        G2 --> G3["Download"] --> G4["Download to…"] --> G5["Copy path"] --> G6["Rename… F2"]
    end
    Folder --> X["Delete…, màu đỏ"]
    File --> X
    subgraph Empty["Menu chỗ trống: thư mục đang xem"]
        E1["New folder"] --> E2["New file"] --> E3["Upload here…"] --> E4["Refresh ⌘R hoặc F5"] --> E5["Copy path"] --> E6["Open in Shell, chỉ SSH"]
    end
```

- Lệnh trong menu của dòng nhắm tới **cả selection** nếu dòng nằm trong đó; nếu không thì chỉ dòng đó.
- Follow bỏ qua file nén và thư mục; khi chỉ có file nén, mục Follow bị làm mờ. Open a copy bỏ qua thư mục.
- Rename và Copy path luôn chỉ cho dòng của menu.
- Không có Permissions…: đổi quyền bằng `chmod` trong Shell. Cột Permissions vẫn để xem.

Follow vào đâu, theo setting **Follow from Files** (Settings › Live & remote › Devices):

```mermaid
flowchart TD
    FO["Follow, Follow N files, Follow logs in it"] --> SET{"Follow from Files?"}
    SET -- "A new Live Log Space, mặc định" --> NEW["Live Log Space mới"]
    SET -- "The open Live Log Space of the Device" --> OPEN{"Có Live Log Space đang mở tab và theo dõi Device này?"}
    OPEN -- có --> JOIN["Thêm vào cái mới nhất trong số đó"]
    OPEN -- không --> NEW
```

"Follow logs in it":

```mermaid
flowchart TD
    FL["Follow logs in it trên một thư mục"] --> HAS{"Thư mục đã có file .log?"}
    HAS -- có --> LG["Mở Live Log Space theo dõi glob dir/*.log; file .log mới xuất hiện sau cũng được đọc"]
    HAS -- chưa --> WT["Dòng Waiting for *.log in dir… · Cancel trong Files"]
    WT --> LOOK["Xem lại thư mục mỗi Look for new files every, mặc định 5 s"]
    LOOK --> FOUND{"Có file .log?"}
    FOUND -- có --> LG
    FOUND -- chưa --> LOOK
    WT -- Cancel --> STOP["Thôi chờ"]
    WT -- "mất kết nối" --> STOP
```

**Đã chốt**
- "Follow logs in it" thay cho "Pick every log in it".
- Thư mục chưa có `.log` thì chờ ngay trong Files, không mở Live Log Space rỗng (module live xoá Live Log Space không có file).
- Bỏ hộp Permissions… (lưới Read/Write/Execute, ô Octal, Apply to everything inside).
- Có setting "Follow from Files".

**Còn mở**
- So với MobaXterm vẫn thiếu: "Open with…" (mở bằng editor ngoài, change `files-edit-in-editor` riêng), "Properties" (kích thước cả thư mục), middle-click dán đường dẫn vào Shell.

---

## 5. Bàn phím

Các phím chỉ có tác dụng khi **danh sách là thứ được nhấn gần nhất**: chúng chỉ được gắn lúc đó. Phím gõ trong Shell, ô đường dẫn hay ô Filter, kể cả chữ cái, thuộc về ô đó.

```mermaid
flowchart LR
    subgraph Move["Di chuyển và chọn"]
        K1["↑ ↓: di con trỏ và chọn"]
        K2["Shift+↑ ↓: chọn rộng ra từ anchor"]
        K3["Home, End: dòng đầu, dòng cuối"]
        K4["PageUp, PageDown: số dòng đang hiện, trừ một"]
        K5["Gõ chữ: tới tên bắt đầu bằng các chữ gõ trong 1 giây, không phân biệt hoa thường"]
        K6["⌘Space, ⌥Space trên Mac: thêm hoặc bỏ dòng dưới con trỏ"]
        K7["⌘A: chọn mọi dòng đang hiện"]
        K8["Esc: bỏ chọn, đóng menu, huỷ ô tên"]
    end
    subgraph Nav["Đi lại"]
        N1["Enter, ⌘↓: lệnh mặc định"]
        N2["⌘↑, Alt+↑: lên thư mục cha"]
        N3["Backspace: lên thư mục cha, chỉ Windows và Linux"]
        N4["⌘[ ⌘] trên Mac, Alt+← → nơi khác: Back, Forward"]
        N5["⌘R trên Mac, F5: Refresh"]
        N6["⌘L: sửa đường dẫn"]
    end
    subgraph Act["Hành động"]
        A1["Delete, ⌘⌫: hỏi xoá"]
        A2["F2: đổi tên dòng dưới con trỏ"]
        A3["⌘C: copy đường dẫn các dòng đã chọn"]
        A4["⌘F: mở Filter"]
    end
```

Lệnh mặc định của Enter:

```mermaid
flowchart TD
    E["Enter"] --> Q{"Selection là đúng một thư mục?"}
    Q -- có --> O["Vào thư mục đó"]
    Q -- không --> ONE{"Đúng một file?"}
    ONE -- có --> D["Như double-click: Edit… trên SSH, nếu không thì Open a copy"]
    ONE -- không --> F["Open a copy các file đã chọn; thư mục bị bỏ qua"]
```

Khi một dialog đang mở, Enter là nút chính và Esc là Cancel; các phím khác của danh sách không làm gì.

**Đã chốt**
- Trên Mac, Return là mở; đổi tên bằng F2.
- Có type-ahead, Refresh, Home/End, PageUp/PageDown.
- Trên Mac, Backspace không làm gì.
- ⌘O không dùng ở đây vì là phím Open của cả app.
- PageUp/PageDown đi theo chiều cao thật của danh sách.

---

## 6. Ô đường dẫn, Back, Forward, Up, Home

```mermaid
flowchart TD
    BC["Breadcrumb: / › var › log › api ›"] -- "bấm một đoạn" --> GO["Tới thư mục đó"]
    BC -- "bấm chỗ trống của ô, hoặc ⌘L" --> ED["Ô chữ, cả đường dẫn được chọn"]
    ED --> W{"Gõ gì?"}
    W -- "glob trong thư mục đang xem" --> G["Chọn ngay mọi file khớp, làm mờ file không khớp"]
    W -- "thư mục hoặc thư mục khác" --> SG["Gợi ý thư mục con khớp đoạn cuối; thư mục khác được list sau 300 ms"]
    SG -- Tab --> CP["Điền thư mục gợi ý đầu tiên, thêm /"]
    ED -- Enter --> NAV["Tới đó: thư mục thì list, file thì chọn, glob thì chọn file khớp"]
    ED -- Esc --> RS["Trả lại đường dẫn lúc bắt đầu sửa"]
    ED -- "click ra ngoài" --> BC
    NAV --> BC
```

```mermaid
flowchart LR
    UP["Up, ⌘↑, Alt+↑"] --> PAR["Thư mục cha, tắt ở /"]
    BK["Back"] --> PREV["Thư mục trước"]
    FW["Forward"] --> NEXT["Thư mục mà Back vừa rời"]
    HO["Home"] --> H["Home trên server; Device không cho biết thì về Default Logs"]
    PAR --> LEFT["Thư mục vừa rời được chọn sẵn và cuộn tới, nếu nó nằm trong danh sách"]
    PREV --> LEFT
    NEXT --> LEFT
```

- Lịch sử Back/Forward nhớ tối đa 50 thư mục cho mỗi Device, trong lần chạy app này.
- Mọi lần chuyển thư mục khác Back/Forward đều thêm vào lịch sử, kể cả khi Files đi theo thư mục của Shell.

**Đã chốt**
- Chỉ chuyển thư mục khi nhấn Enter, không list theo từng chữ gõ.
- Có breadcrumb, gợi ý thư mục con, Tab để hoàn tất tên.
- Click ra ngoài khi đang sửa thì giữ nguyên chữ đã gõ (để glob vừa gõ vẫn còn khi bấm Follow); chỉ Esc mới trả lại.

---

## 7. Filter, sort và cột

```mermaid
flowchart LR
    FT["Nút 🔍 hoặc ⌘F"] --> FI["Ô Filter mở tại chỗ nút 🔍, trong dòng đường dẫn: chỉ hiện tên có chứa chuỗi, không phân biệt hoa thường"]
    FI --> FE["Esc hoặc nút X: đóng Filter"]
    FI --> FN["Không còn dòng nào: ghi No names contain …"]
    SH["Bấm tên cột"] --> S1["Name: A tới Z trước. Size, Modified: lớn nhất, mới nhất trước"]
    S1 --> S2["Bấm lần nữa: đảo chiều"]
    S2 --> S3["Thư mục luôn ở trên"]
    CM["Nút Columns ở header"] --> C1["Bật hoặc tắt Permissions, Owner"]
```

- Filter không đổi selection và không đổi ô đường dẫn. Chuyển thư mục thì Filter tự đóng.
- Sort và cột được lưu, dùng chung cho mọi Device.

**Đã chốt**
- Size và Modified bấm lần đầu là giảm dần.
- Cột Permissions giữ dạng `-rw-r--r--`, không đổi sang octal.

**Còn mở**

---

## 8. Upload và trùng tên

Lối vào: nút Upload (hộp chọn file; trên Mac chọn được cả thư mục), "Upload here…" ở menu thư mục và menu chỗ trống, "Upload a folder here…" ở menu thư mục, hoặc thả file và thư mục từ máy lên danh sách.

```mermaid
flowchart TD
    U["Chọn hoặc thả file và thư mục"] --> PL["Lập kế hoạch: đi qua cây local, tạo thư mục còn thiếu trên server"]
    PL --> C{"Tên đã có trên server?"}
    C -- không --> Q["Vào hàng đợi Transfers"]
    C -- "thư mục trùng" --> MG["Gộp vào thư mục đó, không hỏi"]
    MG --> C2{"File bên trong trùng?"}
    C2 -- không --> Q
    C2 -- có --> ASK
    C -- "file trùng" --> ASK["Dialog: file đã có, với size và giờ sửa của bản There và bản New"]
    ASK -- "Keep both, hoặc Enter" --> KB["Đổi thành name (1).ext"] --> Q
    ASK -- "Overwrite, chỉ bằng chuột" --> Q
    ASK -- "Skip, hoặc Esc" --> SK["Bỏ file đó"]
    ASK -.->|Apply to all N| ALL["Dùng câu trả lời cho mọi file còn trùng"]
```

- File không trùng vẫn chạy trong lúc dialog đang hỏi.

**Đã chốt**
- Thư mục trùng thì gộp mà không hỏi, như MobaXterm.
- Keep both đặt `name (1).ext`.
- Dialog ghi size và giờ sửa của cả hai bản.
- Keep both là nút chính (Enter), nên Enter không bao giờ ghi đè.

---

## 9. Download

```mermaid
flowchart TD
    D["Download: nút toolbar hoặc menu"] --> W1{"Thư mục hay file?"}
    W1 -- file --> A["Lưu vào Download folder; trùng tên thì tự đặt app (1).log, app (2).log; không hỏi"]
    W1 -- thư mục --> B["Tải cả cây vào Download folder, dưới một tên còn trống: logs, rồi logs (1)"]
    DT["Download to…: menu"] --> PK["Chọn thư mục trên máy"] --> C{"Tên đã có ở đó?"}
    C -- không --> Q["Vào hàng đợi"]
    C -- có --> ASK["Dialog như upload: Overwrite, Skip, Keep both"]
```

- Download folder đặt trong Settings › Live & remote › Devices, mặc định `~/Downloads`.
- Download một Remote File từ Live Log Space (Open in full) vẫn đặt tên theo quy tắc cũ: thêm tên Device ở đầu.
- Kéo dòng ra Finder hoặc Explorer **chưa làm được**, vì nsh chưa cho kéo file ra ngoài app (nhóm task 8).

**Đã chốt**
- Download nhanh từ Files dùng `app (1).log`, cùng kiểu với Keep both.

- Download từ Live Log Space giữ kiểu tên cũ (`prod-2-app.log`), vì đổi thì đụng spec device-connection.

---

## 10. Hàng đợi Transfers

Mỗi Device chạy cùng lúc nhiều nhất **Files copied at once** file (Settings › Live & remote › Devices, 1 tới 8, mặc định 4), còn lại chờ. Một thư mục là **một dòng**, ghi tiến độ theo file và theo byte.

```mermaid
stateDiagram-v2
    state "Waiting" as W
    state "Đang chạy: 42% · 3/10 files · 1.2/2.9 MB · 800 KB/s" as R
    state "Uploaded hoặc Saved, kèm Show in Finder khi là download" as OK
    state "Failed: lý do, hoặc 2 of 10 files failed, kèm Retry" as F
    state "Cancelled · 3/10 files" as C

    [*] --> W: thêm vào hàng đợi
    W --> R: có chỗ trong 4 file
    R --> OK: xong hết
    R --> F: có file lỗi
    F --> W: Retry, chỉ các file lỗi, cùng dòng
    W --> C: Cancel
    R --> C: Cancel, file đang dở bị bỏ
    W --> [*]: ×, huỷ rồi bỏ dòng
    R --> [*]: ×, huỷ rồi bỏ dòng
    OK --> [*]: × hoặc Clear finished
    F --> [*]: × hoặc Clear finished
    C --> [*]: × hoặc Clear finished
```

- File đã chép xong trước khi Cancel thì vẫn giữ; file upload dở bị xoá trên server.
- Retry không chép lại file đã xong. Retry chỉ nhớ trong lần chạy này: mở lại app thì dòng Failed không còn Retry.
- Dòng thư mục cập nhật tối đa khoảng 10 lần mỗi giây.

Vì sao có giới hạn: mọi transfer của một Device đi chung một kết nối SSH với Shell và các file đang Follow. Chép quá nhiều file cùng lúc làm Shell và log live chậm đi, và nhiều server giới hạn số kênh một kết nối được mở (OpenSSH mặc định `MaxSessions 10`).

**Đã chốt**
- Có Retry cho dòng Failed.
- Không có Pause; mỗi dòng có nút × để bỏ (dòng đang chạy thì huỷ trước).
- Số file cùng lúc đặt được trong Settings.

---

## 11. Delete và dialog nổi

Delete? và trùng tên mở thành dialog nổi giữa panel Files: phần còn lại của panel mờ đi và không nhận click. Enter là nút chính, Esc là Cancel. Shell bên cạnh vẫn dùng được, và phím gõ trong Shell vẫn thuộc về Shell.

```mermaid
flowchart TD
    DEL["Delete…, phím Delete, nút toolbar"] --> CNT["Đếm trước nội dung thư mục"]
    CNT --> ASK["Dialog: Delete old/ (2 files, 1 folder) from prod-2? It cannot be undone."]
    ASK -- "Cancel, hoặc Esc" --> X["Không làm gì"]
    ASK -- "Delete, hoặc Enter" --> RUN["Xoá file trước, rồi thư mục từ trong ra; dòng Deleting… 12/40 và nút Stop trong panel"]
    RUN --> RES{"Có mục không xoá được?"}
    RES -- không --> DONE["Danh sách làm mới"]
    RES -- có --> NOTE["Báo: N items not deleted: lý do đầu tiên"]
```

**Đã chốt**
- Dialog nổi thay cho hộp trong panel.
- Không còn hộp Permissions…; đổi quyền bằng `chmod` trong Shell.
- Xoá là xoá hẳn (server không có thùng rác); dialog hỏi trước là đủ.

---

## 12. Tạo mới, đổi tên, và liên kết với Shell

```mermaid
flowchart TD
    NF["New folder hoặc New file: toolbar hoặc menu chỗ trống"] --> NI["Dòng mới ở đầu danh sách, ô chữ có sẵn New folder hoặc untitled.txt"]
    RN["Rename…, F2"] --> RI["Tên trên dòng thành ô chữ; chọn sẵn phần tên, không chọn đuôi"]
    NI --> K{"Người dùng"}
    RI --> K
    K -- Enter --> OK{"Tên hợp lệ và chưa có?"}
    OK -- có --> DONE["Tạo hoặc đổi tên; dòng đó được chọn"]
    OK -- không --> ERR["Báo dưới ô: name already exists; ô vẫn mở"]
    K -- Esc --> CAN["Huỷ: dòng mới biến mất, tên cũ giữ nguyên"]
    K -- "click ra ngoài" --> OUT{"Đang Rename hay New?"}
    OUT -- Rename --> OK
    OUT -- New --> CAN
    OS["Open in Shell: toolbar, menu thư mục, menu chỗ trống"] --> CD["Gõ cd vào Shell như người dùng gõ, rồi focus Shell"]
    FC["Follow Shell folder: nút bật tắt"] --> FS["Khi Shell cd sang đâu, Files đi theo; không theo chiều ngược lại"]
```

- Tên vừa bị từ chối thì click ra ngoài không thử lại; Esc huỷ.

**Đã chốt**
- Sửa ngay trên dòng như Explorer; Esc dùng được cho cả New và Rename.

**Còn mở**
- **Follow Shell folder** là nút bật/tắt trên toolbar. Khi bật, mỗi lần bạn `cd` trong Shell, Files tự chuyển sang thư mục đó (chiều ngược lại thì không: đổi thư mục trong Files không gõ `cd` vào Shell; muốn vậy thì dùng Open in Shell). Hiện nút **tắt** sẵn. MobaXterm bật sẵn từ v25.2. Bạn muốn bật sẵn không?

---

## 13. Nếu sau này thêm tree (chưa làm)

Báo cáo nghiên cứu khuyên chưa thêm. Đây là cách nó sẽ hoạt động nếu thêm, để bạn quyết.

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
- Nhược: mỗi lần mở là một lần list qua mạng; Follow Shell folder, breadcrumb và Back/Forward khó hiểu hơn khi nhiều thư mục mở cùng lúc.

**Còn mở**
- **Tree** nghĩa là danh sách mở thư mục con ngay tại chỗ (như cây thư mục bên trái của VS Code hay Explorer), thay vì mỗi lần chỉ thấy một thư mục như bây giờ. Lợi ích chính: chọn file ở nhiều thư mục cùng lúc rồi Follow một lần. Hiện có thể làm việc đó bằng glob (`/var/log/*/app.log`) hoặc "Follow logs in it". Có cần tree không?
