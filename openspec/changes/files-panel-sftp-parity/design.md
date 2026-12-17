## Context

Hiện trạng của Device Files:

- Giao diện nằm ở `devices/files.rs`: thanh công cụ (Upload, Download, New folder, Delete, Follow the Shell’s folder, Refresh), ô đường dẫn (thư mục, file hoặc glob), danh sách Name/Size/Modified có menu ⋯, thanh chọn với Open a copy và Follow.
- Logic nằm ở `devices/mod.rs`: `list`, `upload_to`, `download`, `transfer`, `mkdir`, `rename`, `delete`, `sync_cwd`.
- Trait `Remote` (`device/remote.rs`) có hai bản cài: `ssh.rs` (bản thật) và `fake.rs` (dùng trong test).
- Mỗi thao tác của `ssh.rs` gọi `s.open_sftp()`, tức là mở một channel và một subsystem sftp mới cho mỗi lần list, mkdir, rename hay delete.
- `browse::list_dir` sắp sẵn thư mục trước rồi theo tên, và gọi thêm một `stat` cho mỗi symlink.
- `transfer` spawn mọi file cùng lúc, chưa có hàng đợi. Trong khi đó spec đã ghi "cái đầu đang chạy, cái sau chờ".
- Download luôn lưu vào `~/Downloads` theo luật đặt tên riêng của log_core. Spec có "Download to…" nhưng code chưa làm.
- Checkbox của thư mục đang để opacity 0, nên thư mục không tick được.
- nsh-core 0.10.0 chỉ nhận file kéo vào app (`on_file_drop`). `drag_value` chỉ dùng được giữa các phần trong app, chưa kéo được file ra Finder hoặc Explorer.
- Người dùng chạy app trên Windows 11 Cloud PC, nên mọi thứ phải chạy được ở cả macOS và Windows.

## Goals / Non-Goals

**Goals:**

- Device SSH làm được các việc SFTP browser của MobaXterm làm hằng ngày: duyệt, sắp xếp, lọc, xem quyền, chọn nhiều, phím tắt, truyền cả thư mục, hỏi khi trùng tên, chmod, tạo file, xoá đệ quy.
- Giữ nguyên mục đích chính của Files là chọn log để đọc. Tick, glob, Follow và Open a copy hoạt động như cũ.
- Thao tác duyệt nhanh hơn nhờ dùng chung một SFTP session.

**Non-Goals:**

- Mở file bằng editor hoặc app mặc định rồi tự upload khi lưu (để một change sau).
- ADB, vì chưa có Remote. Các phương thức mới có cài mặc định trả về "not supported".
- Đồng bộ thư mục hai chiều, so sánh thư mục, bookmark thư mục.
- Copy hay move giữa hai Device.

## Decisions

### 1. Một SFTP session cho mỗi Device, mở lại một lần khi lỗi

`RemoteSession` giữ thêm một `tokio::sync::Mutex<Option<SftpSession>>` (hoặc `OnceCell` có thể xoá). `list`, `mkdir`, `rename`, `delete`, `chmod`, `create_file`, `walk`, `exists` và `stat_many` đều lấy session này. Khi một request lỗi ở mức channel (EOF, channel đã đóng), app bỏ session cũ, mở session mới và thử lại đúng một lần. Disconnect thì bỏ session.

Transfer vẫn mở session riêng cho mỗi file, để một file lớn không chiếm hàng đợi request của thao tác duyệt.

- Cách khác: một pool nhiều session. Bỏ, vì `SftpSession` của russh-sftp đã cho nhiều request chạy song song trên `&self`.

### 2. `FileEntry` thêm quyền, owner và đích của link

```rust
pub struct FileEntry {
    pub name: String, pub is_dir: bool, pub size: u64, pub modified: Option<u64>,
    pub perm: Option<u32>,          // các bit mode, 0o7777
    pub owner: Option<String>,      // tên nếu server gửi, không thì uid
    pub group: Option<String>,
    pub link_target: Option<String>,// Some khi là symlink
}
```

Ưu tiên lấy `user` và `group` từ attributes hoặc longname của SFTP v3 nếu russh-sftp có. Không có thì hiện uid và gid dạng số. Đích của link lấy bằng `read_link` và chỉ đọc khi entry là symlink. `stat` cho symlink vẫn giữ để biết link trỏ tới thư mục hay file.

Cách sắp xếp không nằm trong `list_dir`. `list_dir` trả danh sách theo tên, giao diện tự sắp xếp. Dùng lại `sort_entries` và `filter_entries` đang có trong `browse.rs`: bỏ `#[cfg(test)]` và để giao diện gọi.

### 3. Click chọn, double-click mở, không còn checkbox

Làm theo MobaXterm, Explorer và Finder, và theo báo cáo `reports/Tương tác chọn file kiểu MobaXterm.md`. Panel cũ gộp hai thứ làm một: tick vừa là selection vừa là hàng chờ Follow, và click vào file thì tick thay vì mở. Giờ tách ra:

- **Selection** (`rt.ticks`, tên giữ nguyên trong code): những dòng mà lệnh sẽ nhắm tới, cả thư mục (đường dẫn kết thúc bằng `/`). Chọn một dòng không đọc gì qua mạng.
- **Lệnh mặc định**: thư mục thì mở; file thì Open a copy (xem, đọc một lần). Double-click, Enter và mục in đậm của menu là lối vào của lệnh đó. Follow là lệnh riêng: nút "Follow N files" ở thanh dưới và mục Follow trong menu. Khi change `files-edit-in-editor` xong, lệnh mặc định của file thành Edit (Decision 13).

| Thao tác | File | Thư mục |
|---|---|---|
| Click | chỉ chọn dòng này | chỉ chọn dòng này |
| Cmd-click (Ctrl-click trên Windows) | thêm hoặc bỏ dòng khỏi selection | như file |
| Shift-click | chọn khoảng từ dòng neo tới dòng này | như file |
| Double-click | Open a copy file này | mở thư mục |
| Chuột phải, hoặc ⋯ | menu cho cả selection nếu dòng nằm trong đó; nếu không thì chọn riêng dòng này rồi mở menu | như file |

- Selection hiện bằng nền màu nhấn, con trỏ dòng là viền trái: hai thứ khác nhau.
- Thanh dưới ghi "N selected" kèm Clear, và nút ghi số file, ví dụ "Follow 3 files". Như vậy selection vẫn thấy được dù không còn checkbox (lo ngại chính của Microsoft về danh sách chọn nhiều không có checkbox).
- Double-click chỉ tác động lên đúng dòng được click, không lên cả selection (FileZilla cho thấy Shift+double-click lên cả selection dễ bấm nhầm).
- Chuyển sang thư mục khác bỏ selection, như mọi file manager. Muốn đọc file ở nhiều thư mục thì dùng glob.
- Danh sách vẫn phẳng, chưa có tree.
- Cách khác: giữ checkbox như một tuỳ chọn, như "Item check boxes" của File Explorer. Bỏ, vì không app SFTP hay khung file explorer của IDE nào làm vậy, và người dùng dùng chuột, không dùng màn hình cảm ứng.

### 4. Bàn phím có con trỏ dòng riêng

| Phím | Tác dụng |
|---|---|
| ↑ / ↓ | di con trỏ, và chọn riêng dòng đó (chọn không tốn gì, nên selection đi theo con trỏ) |
| Shift+↑ / Shift+↓ | mở rộng selection từ dòng neo |
| Space | thêm hoặc bỏ dòng dưới con trỏ |
| Enter hoặc ⌘↓ | lệnh mặc định: chỉ chọn đúng một thư mục thì mở nó; còn lại thì Follow các file đã chọn |
| Backspace hoặc ⌘↑ | lên một thư mục |
| Delete hoặc ⌘⌫ | Delete… (hỏi trước) |
| F2 | Rename… (Return không đổi tên như Finder: trên cả hai hệ điều hành Return là mở) |
| ⌘A | chọn mọi dòng đang hiện (theo Filter) |
| Esc | bỏ selection |
| ⌘C | copy đường dẫn các dòng đã chọn |

Phím chỉ có tác dụng khi danh sách đang có focus (`When` của keymap), không ăn phím của Shell hay ô đường dẫn. Đây là chỗ cần cẩn thận vì Terminal có một input ẩn.

### 5. Filter khác glob

Ô Filter nằm trên header, hiện ra khi bấm icon kính lúp hoặc ⌘F lúc danh sách có focus. Ô này chỉ ẩn bớt dòng, không đổi `rt.path` và không tick. Đổi thư mục thì Filter tự xoá.

Glob ở ô đường dẫn giữ nguyên nghĩa "chọn để đọc, kể cả file sẽ xuất hiện sau".

### 6. Hàng đợi Transfer theo Device

Mỗi Device có một hàng đợi `VecDeque<Job>` và tối đa 4 job chạy cùng lúc. `transfer()` hiện có trở thành phần chạy một job.

Một Transfer thư mục là một dòng `Transfer` có thêm `files_done/files_total`. Bên dưới nó là nhiều job file. Huỷ dòng thư mục thì huỷ cả các job đang chờ lẫn đang chạy. Cờ huỷ là một `AtomicBool`, được kiểm tra trong callback tiến độ.

Bước đi qua cây thư mục:

- Upload: đi cây local bằng `walkdir` (đã có sẵn trong workspace thì dùng, chưa có thì `std::fs::read_dir` đệ quy).
- Download: đi cây remote bằng `Remote::walk(dir) -> Vec<(rel_path, FileEntry)>`.
- Tạo thư mục đích trước, rồi xếp các file vào hàng đợi.
- Symlink tới thư mục thì không đi vào, để tránh vòng lặp. Symlink tới file thì chép nội dung.

### 7. Trùng tên: hỏi một lần cho mỗi lô

Trước khi xếp job, app kiểm tra tên đích đã có chưa, dùng `Remote::exists` (stat) cho upload và `Path::exists` cho Download to…. Có trùng thì hiện hộp trong panel (giống `ask_delete`), không phải cửa sổ modal: "`app.log` đã có ở `/var/log/` — Overwrite · Skip · Keep both · [ ] Apply to all". Keep both đặt tên `name (1).ext`.

Khi trùng là thư mục, app hỏi một lần cho cả thư mục rồi gộp vào (merge). Các file trùng bên trong được hỏi tiếp, trừ khi đã chọn Apply to all.

Download nhanh vào Download folder không hỏi và vẫn dùng luật đặt tên tránh trùng hiện có, vì đó là đường nhanh và test đang dựa vào nó.

### 8. Xoá đệ quy bằng SFTP

Xoá thư mục bằng cách đi cây qua SFTP, xoá file trước rồi thư mục từ trong ra ngoài. Hộp xác nhận lấy số lượng trước bằng `walk`, ví dụ "Delete `api/` (128 files, 6 folders) from prod-2? It cannot be undone.". Khi đang xoá, panel ghi tiến độ và có Cancel.

- Cách khác: `exec("rm -rf '<path>'")`. Nhanh hơn với cây lớn, nhưng phải quote đường dẫn, phụ thuộc shell của server, và không cho tiến độ hay huỷ. Bỏ. Để lại Open Question nếu cây quá lớn.

### 9. Permissions… (bỏ ở 7d, xem Decision 14)

Hộp thoại có lưới 3×3 checkbox (Read/Write/Execute × Owner/Group/Others) và ô octal hai chiều (sửa bên này thì bên kia đổi theo). Với thư mục có thêm "Apply to everything inside". App dùng `setstat` chỉ với trường permissions. Lỗi của từng file được gom lại và hiện số file lỗi.

Khi tick nhiều dòng, hộp mở với quyền của dòng đầu, và áp cho mọi dòng đã tick.

### 10. Open in Shell

App ghi `cd '<path>'\n` vào Device Shell bằng `write_term`, trong đó dấu `'` được escape thành `'\''`. Shell được focus. Nếu "Follow the Shell’s folder" đang bật thì Files tự ở đúng thư mục đó. Khi Shell đang chạy một chương trình (không ở prompt), lệnh vẫn được gõ vào, giống MobaXterm. Tooltip ghi rõ điều này.

### 11. Kéo ra Finder hoặc Explorer cần nsh

nsh 0.10.0 chưa có nguồn kéo ra ngoài app. Hướng làm: thêm vào nsh-core một API kiểu `drag_files_out(names, provider)`. Trên macOS dùng `NSFilePromiseProvider`, trên Windows dùng `IDataObject` với `CFSTR_FILEDESCRIPTOR`/`FILECONTENTS` hoặc CF_HDROP vào thư mục tạm rồi chép. Khi người dùng thả, app tải về đúng thư mục đích.

Nếu nsh không thể làm sớm, cách tạm là tải vào thư mục tạm rồi kéo ra như file local bằng CF_HDROP hoặc NSURL, nhưng như vậy phải tải xong mới kéo được.

Task của phần này đứng riêng ở cuối để không chặn phần còn lại.

### 12. Nơi lưu các lựa chọn

Trong `prefs.rs`:

- `files_sort: (key, asc)`: dùng chung cho mọi Device.
- `files_columns: {perm, owner}`.
- `download_dir: Option<PathBuf>`: None nghĩa là `~/Downloads`.

Setting "Download folder" nằm trong Settings, phần Devices.

### 13. Hành vi quen thuộc (sau UX review)

Nguyên tắc: khi Files khác Explorer, Finder, WinSCP hay MobaXterm mà không có lý do của riêng app đọc log, theo thói quen của họ. Windows thắng khi hai nền tảng khác nhau. `ux-review.md` ghi từng câu hỏi và câu trả lời.

- **Menu tại con trỏ.** Chuột phải mở menu ở vị trí chuột; ⋯ mở dưới nút. Chuột phải chỗ trống mở menu của thư mục đang xem (New folder, New file, Upload here…, Refresh, Copy path, Open in Shell). Thay cho Implementation note của Decision 3.
- **Sửa trên dòng.** Rename đổi ô tên của dòng thành ô sửa, chọn sẵn tên không gồm đuôi. New folder và New file chèn một dòng mới ("New folder", "untitled.txt") ở chế độ sửa. Enter lưu, Esc hoặc click ra ngoài huỷ (New) hoặc lưu (Rename, như Explorer). Lỗi "already exists" hiện dưới ô sửa, ô vẫn mở.
- **Dialog nổi.** Delete? và trùng tên (Permissions đến 7d) là dialog nổi giữa panel Files, chặn chuột và phím của Files nhưng không chặn Shell. Bỏ hộp trong panel ở Decision 7 và 9; tiến độ "Deleting… 12/40" vẫn là một dòng trong panel vì không cần trả lời.
- **Lịch sử.** Mỗi Device giữ một danh sách thư mục đã đi (Back/Forward), không lưu qua lần mở app. Lên thư mục cha, Back hay Forward thì chọn và cuộn tới thư mục vừa rời.
- **Ô đường dẫn.** Liệt kê qua mạng chỉ khi Enter (bỏ liệt kê khi gõ). Khi gõ, gợi ý thư mục con lấy từ danh sách đã có của thư mục cha, chỉ list thêm khi gõ qua `/` và chờ 300 ms. Glob trong thư mục đang xem làm mờ ngay vì không cần list. Không focus thì là breadcrumb; click vào chữ hoặc ⌘L để sửa.
- **Phím.** Thêm type-ahead (gõ trong 1 s nối thành tiền tố, không phân biệt hoa thường), F5/⌘R, Home/End, PageUp/PageDown, Alt+↑, Alt+←/→, ⌘[ ⌘]. Space trơn bỏ, thay bằng Ctrl/⌘+Space. Backspace lên thư mục cha chỉ trên Windows và Linux. Enter vẫn là mở trên cả Mac (không đổi tên như Finder), vì mở là việc chính của app.
- **Sort.** Hướng mặc định theo cột: Name tăng dần, Size và Modified giảm dần.
- **Double-click file = xem, không Follow.** Người dùng double-click để xem nội dung và có thể sửa; Follow đã có nút ở thanh dưới. Trong change này double-click và Enter là Open a copy. Change `files-edit-in-editor` sẽ đổi thành Edit bằng editor có sẵn của máy (file thường), giữ Open a copy cho file nén và file lớn. App không mang editor hay trình render riêng, để không nặng.
- **Follow logs in it.** Follow glob `<thư mục>/*.log` (file mới khớp cũng được đọc), dùng đường Follow glob đã có.
- **Tên khi Download nhanh trùng.** `app (1).log`, cùng luật với Keep both. Thay cho "giữ luật đặt tên hiện có" ở Decision 7: thêm tên Device ở đầu không ai đoán được.
- **Retry và Show in folder.** Retry xếp lại đúng các file lỗi của dòng (thư mục thì chỉ file lỗi). Show in Finder/Explorer dùng API mở thư mục của hệ điều hành và chọn file.
- **Permissions đệ quy (bỏ ở 7d).** Thư mục nhận đúng mode; file nhận mode bỏ các bit execute, trừ file vốn có execute (như `chmod -R u=..,g=..,o=..X`). Hộp ghi "Execute applies to folders and to files that already run".

## Risks / Trade-offs

- [Phím tắt của danh sách tranh phím với Shell hoặc ô đường dẫn] → Chỉ gắn phím khi danh sách có focus, và có test riêng cho trường hợp đang gõ trong Shell.
- [Session dùng chung bị treo thì mọi thao tác duyệt cùng treo] → Mỗi request có timeout (ví dụ 15s). Hết giờ thì bỏ session và mở lại.
- [Thư mục hàng nghìn file làm `rt` cập nhật quá nhiều] → Tiến độ của Transfer thư mục được gộp, tối đa khoảng 10 lần mỗi giây như hiện nay. Từng file con không thành một dòng riêng.
- [Xoá đệ quy qua SFTP chậm với cây lớn] → Có tiến độ và Cancel, và hộp xác nhận báo trước số lượng.
- [Hai cột mới làm dock hẹp bị chật] → Ẩn mặc định. Bật lên thì cột Name co lại và tên bị cắt bằng `…`.
- [Kéo ra ngoài app phụ thuộc nsh] → Tách thành nhóm task cuối. Phần còn lại vẫn ship được.
- [Đổi `FileEntry` làm hỏng Fake Remote và test] → Thêm các trường mới là `Option`, với `Default`.

## Implementation notes

What the code does where it differs from the decisions above:

- **Decision 1:** the shared session lives in `SshRemote` (`device/ssh.rs`, keyed by Server id, reset when the `RemoteSession` changes), not in log_core's `RemoteSession`. log_core stays unchanged apart from `DirEntry`.
- **Decision 2:** owner and group names come from `/etc/passwd` and `/etc/group`, read once per session over SFTP. russh-sftp drops the SFTP v3 longname, so the names cannot be taken from there. Sorting and filtering are in `devices/files_view.rs` on `FileEntry`, instead of reusing log_core's `sort_entries` on `DirEntry`.
- **Decision 3:** a right click opens the menu at the pointer; the ⋯ opens it under the button. Middle-click to paste a path into the Shell (as MobaXterm does) is not done.
- **Decision 4:** ⌘O is not bound in Files: it is the app's Open.
- **Decision 4:** the keys are app bindings (`When::NotEditing`), mounted only while the list was the last thing pressed (`Devs::list_on`, a signal). A key typed in the Shell or a field never reaches them, letters for type-ahead included. Rows are not focus stops, so Return reaches the bindings.
- **Decision 6:** `Remote::upload` takes a `stop` flag. Downloads stop through `download_until`, which wraps the writer. `Remote::walk` has a default built on `list`.
- **Decision 7:** a folder that clashes is merged without asking, as the spec says. Only the files inside that clash are asked about, and each one answered becomes its own Transfer row.
- **Home:** `Remote::home_dir` (SFTP `canonicalize(".")`). When the Device does not say, it falls back to the Default Logs folder.
- **Download folder:** a new setting kind, `prefs::Kind::Folder`, under Settings › Live & remote › Devices.
- **Decision 13 (7c):**
  - ⌘Space is bound as the spec says, but macOS gives it to Spotlight unless the user changed that; ⌥Space does the same (7d).
  - Back and Forward also have buttons in the path row, beside Up and Home.
  - In the name-taken dialog, Esc is Skip; Enter is Keep both since 7d.
  - "Follow logs in it" follows the Live Glob `<dir>/*.log` through the same code as the Open picker. A folder with no `.log` file yet is waited on in Files (a "Waiting for *.log in …" row with Cancel), looked at every "Look for new files every"; the first `.log` opens the Live Log Space. No empty Live Log Space is made: the live module removes a Live Log Space that has no file, and a saved Live Glob that matches nothing does not open either. Losing the connection stops the wait.
  - The breadcrumb's suggestions list the folders of the folder shown from its listing; another folder is listed 300 ms after it is typed. Tab takes the first suggestion.
  - A name refused on a row is not tried again when the field loses the focus; Esc (in the field, or on the list) cancels it.
  - Quick Download from Files names a copy `app (1).log`. Download of a Remote File in a Live Log Space keeps the Device-prefix rule.
  - Retry is kept in memory only: after the app restarts, a failed row has no Retry.
- **Decision 14 (7d, second UX review):**
  - Permissions… is gone: its menu item, its dialog, `xfer::chmod` and the recursive X rule. Permissions are changed with `chmod` in the Shell. The Permissions column stays, read only. `Remote::chmod` stays: Edit… keeps a file's mode when it uploads.
  - Upload and Download show their word beside the icon; the other toolbar buttons stay icons.
  - ⌥Space adds or takes a row on the Mac, beside ⌘Space. Ctrl+Space is left alone: macOS uses it to switch the input source.
  - PageUp and PageDown move the rows the list shows less one: its height comes from `on_layout` of its scroll view. Before the first layout, 12.
  - "Follow from Files" (Settings › Live & remote › Devices): a new Live Log Space (the default), or the newest Live Log Space with a tab open that follows that Device, a new one when there is none. It applies to Follow, Follow N files and Follow logs in it.
  - The name-taken dialog's main button is Keep both: Enter never overwrites; Overwrite takes a click.
  - Each Transfer row has ×: a finished row goes; a running or waiting one is cancelled first (the files already copied stay), then goes. No Pause.
  - "Files copied at once" (1 to 8, 4 by default) replaces the constant 4: every copy shares the Device's connection with the Shell and the live files, and servers cap the channels one connection opens (OpenSSH's MaxSessions is 10).
- **Upload:** the dialog picks files and folders on macOS. Elsewhere the dialog picks files only, so a folder's ⋯ menu has "Upload a folder here…", and dropping folders works everywhere.

## Open Questions

- Có nên cho `rm -rf` qua exec như một lựa chọn khi cây quá lớn (ví dụ trên 10.000 entry) không?
- nsh là repo người dùng tự sửa được, hay phải chờ upstream có API kéo ra ngoài?
