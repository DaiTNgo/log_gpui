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

### 3. Tick là selection, và áp dụng được cho cả thư mục

`rt.ticks` giữ cả đường dẫn thư mục (kết thúc bằng `/`). Lý do chọn cách này thay cho một selection riêng tách khỏi tick:

- Một tập duy nhất thì Download, Delete, Permissions và kéo ra ngoài đều dùng chung, không phải giải thích tick khác chọn ra sao.
- Follow và Open a copy chỉ nhận file. Thanh chọn ghi kiểu "2 files to read · 1 folder (download, delete)".

Thao tác chuột:

| Thao tác | Thư mục | File |
|---|---|---|
| Click vào dòng | mở thư mục (như cũ) | tick hoặc bỏ tick (như cũ) |
| Click vào checkbox | tick hoặc bỏ tick | tick hoặc bỏ tick |
| Cmd/Ctrl-click | tick hoặc bỏ tick, không mở | tick hoặc bỏ tick |
| Shift-click | tick cả khoảng từ dòng neo tới dòng này | như thư mục |

- Cách khác: làm theo MobaXterm, click là chọn, double-click mới mở. Bỏ, vì sẽ đổi hành vi đã quen và phá các test đang có.

### 4. Bàn phím có con trỏ dòng riêng

Danh sách nhận focus và có con trỏ dòng (`rt.cursor`), khác với tick.

| Phím | Tác dụng |
|---|---|
| ↑ / ↓ | di con trỏ |
| Shift+↑ / Shift+↓ | tick thêm theo hướng di |
| Space | tick hoặc bỏ tick dòng dưới con trỏ |
| Enter | mở thư mục; với file thì tick hoặc bỏ tick |
| Backspace | lên một thư mục |
| Delete hoặc ⌘⌫ | Delete… (hỏi trước) |
| F2 | Rename… |
| ⌘A | tick mọi dòng đang hiện (theo Filter) |
| Esc | bỏ hết tick, hoặc đóng hộp đang mở |
| ⌘C | copy đường dẫn các dòng đã tick |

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

### 9. Permissions…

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
- **Decision 4:** the keys are app bindings (`When::NotEditing`). They act only while the list was the last thing pressed (`list_focus` in `Side`). Rows are not focus stops, so Return and Space reach the bindings.
- **Decision 6:** `Remote::upload` takes a `stop` flag. Downloads stop through `download_until`, which wraps the writer. `Remote::walk` has a default built on `list`.
- **Decision 7:** a folder that clashes is merged without asking, as the spec says. Only the files inside that clash are asked about, and each one answered becomes its own Transfer row.
- **Home:** `Remote::home_dir` (SFTP `canonicalize(".")`). When the Device does not say, it falls back to the Default Logs folder.
- **Download folder:** a new setting kind, `prefs::Kind::Folder`, under Settings › Live & remote › Devices.
- **Upload:** the dialog picks files and folders on macOS. Elsewhere the dialog picks files only, so a folder's ⋯ menu has "Upload a folder here…", and dropping folders works everywhere.

## Open Questions

- Có nên cho `rm -rf` qua exec như một lựa chọn khi cây quá lớn (ví dụ trên 10.000 entry) không?
- nsh là repo người dùng tự sửa được, hay phải chờ upstream có API kéo ra ngoài?
- Có cần cột Permissions dạng octal (`640`) thay cho `-rw-r-----` để tiết kiệm chỗ không?
