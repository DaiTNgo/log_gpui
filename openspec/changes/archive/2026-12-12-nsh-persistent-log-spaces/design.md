## Context

Trong `log_nsh`, `Ws::spaces: Signal<Vec<SharedSpace>>` vừa là danh sách tab vừa là danh sách sidebar. Một `SharedSpace` giữ `Arc<Space>` đã đọc xong file, nên không có Log Space nào "chưa đọc". `close_space` (từ ✕ của tab, palette "Close Log Space" và `Ask::Remove`) xoá phần tử khỏi danh sách đó. Không có gì được lưu về Log Space; `kept_bookmarks.rs` vì thế giữ Bookmark theo đường dẫn file trong `bookmarks.tsv` rồi ráp lại khi gặp Log Space có cùng file.

Trạng thái xem (Search Expression `query`/`regex`, Filter và Highlights `fh`, Focus Tab `fp`, `cols`, `det_cols`, `time_from/to`) là signal chung của cửa sổ: chuyển tab không đổi chúng.

Live Log Space nằm trong `crates/log_nsh/src/live/`, giữ thông tin của mình theo id của Log Space (`live::Info`, `held.rs`).

Các file trạng thái khác của app nằm trong `picker::config_dir()` (`bottom_view.tsv`, `bottom_tabs.tsv`, `keymap.json`, `palette_recent`).

## Goals / Non-Goals

**Goals:**
- Tách "Log Space đã lưu" khỏi "tab đang mở".
- Một bản lưu duy nhất cho mọi Log Space và tab, ghi khi có thay đổi.
- Trạng thái xem theo từng Log Space (và từng File View).
- Mở lại rẻ: tab khôi phục là Dormant, không đọc file.

**Non-Goals:**
- Chuyển Project trong `log_nsh`.
- Đổi `log_gpui` hoặc định dạng session của nó.
- Giữ vị trí cuộn, dòng đang chọn.

## Decisions

### D1. Hai danh sách: `spaces` (bản lưu) và `tabs` (đang mở)
- `spaces: Signal<Vec<SpaceEntry>>`, theo thứ tự sidebar. `SpaceEntry { id, name, kind, sources: Vec<SourceSpec>, file_order, view: ViewState, bookmarks, loaded: Option<Arc<Space>> }`. `SourceSpec` mô tả cách đọc lại một file: `Local(path)`, `ArchiveEntry { archive, inner }`, `RemoteCopy { device, path, data_path }`, `RemoteFile { device, path, starting_time }`, `LiveGlob { device, dir, pattern, stopped }`.
- `tabs: Signal<Vec<TabRef>>`, `TabRef { space: u64, part: Option<usize>, pinned }`. Tab bar đọc `tabs`; sidebar đọc `spaces`.
- `SharedSpace` giữ nguyên làm "cái đang hiện" (`file`), được dựng từ `SpaceEntry.loaded` khi tab được kích hoạt.
- Thay thế: giữ một danh sách và thêm cờ `open`. Bị loại vì tab có thứ tự riêng, File View là tab không phải Log Space, và Pinned Tab.

### D2. Đọc khi mở, bỏ khi không còn tab
`loaded` được điền khi một tab của Log Space được kích hoạt lần đầu (qua `load_space` hiện có) và được thả khi tab cuối cùng của nó đóng, theo đúng luật Warm Tab/Dormant Tab đang có. `close_space` tách thành `close_tab(index)` và `remove_space(id)`.

### D3. Trạng thái xem theo Log Space: lưu khi rời, trả khi vào
Không đổi các signal chung. `activate` ghi trạng thái của tab đang rời vào `ViewState` của nó, rồi đặt các signal từ `ViewState` của tab mới. `ViewState` có kiểu riêng, `serde`, gồm: Search Expression, regex, Filter, Highlights, Focus Tab (Search Expression, Find), chế độ xem, `cols`, `det_cols`, công tắc Log Name Column. File View có `ViewState` riêng trong `SpaceEntry.part_views`.
- Thay thế: biến mỗi signal thành map theo id. Bị loại vì phải sửa mọi chỗ đọc signal.

### D4. Một file `spaces.json` trong thư mục config
Gồm `version`, `spaces` (không có `loaded`), `tabs` và `active`. Được ghi theo kiểu ghi file tạm rồi đổi tên, gom thay đổi trong khoảng 500 ms, và ghi lần cuối khi thoát. Đọc lỗi (JSON hỏng): đổi tên thành `spaces.json.bad`, mở app trống và báo một lần.
- JSON thay vì TSV như các file khác, vì cấu trúc lồng nhau (nguồn, Filter, Focus Tab).

### D5. Remove có Undo
`remove_space` thêm `Undo::RemoveSpace { entry, index, tabs: Vec<(usize, TabRef)> }` vào `undo_stack` hiện có, rồi gọi `did(...)`. Undo đưa entry về đúng chỗ, mở lại các tab ở đúng vị trí. `Ask::Remove` và hộp thoại của nó bị bỏ.

### D6. Dọn dữ liệu theo tham chiếu, khi hết Undo
Khi thông báo Undo của một lần Remove đóng (hoặc lúc thoát), duyệt `spaces` còn lại để lấy tập `data_path` của Remote Copy và các khoá archive cache đang dùng; xoá những gì của Log Space đã Remove mà không nằm trong tập đó. Việc xoá chỉ diễn ra trong thư mục dữ liệu và archive cache của app.

### D7. File thiếu
`Space::open_named` hiện trả lỗi nếu một file không mở được. Đổi thành: mỗi nguồn được mở riêng, nguồn lỗi do không tìm thấy thì thành `SpaceFile` rỗng có cờ `missing`. Archive Entry thiếu trong cache thì gọi lại `archives::expand` trên Archive trước. "Locate…" thay `SourceSpec` của nguồn đó rồi đọc lại Log Space (giữ chỗ của file).

### D8. Live Log Space
Đóng tab cuối dùng đường "Dormant" đang có, cộng thêm việc bỏ Remote Cache (`drop_unused_remote_caches`) và trả Device khi không còn tab nào dùng. Mở lại thì dựng lại Live Log Space từ `SourceSpec` qua `live::follow` với `into = Some(id)`. File Gone không được ghi vào `sources` nữa nên tự nhiên không quay lại.

### D9. Chống trùng khi tạo Static Log Space
Trước khi tạo một Static Log Space mới từ thả file hoặc picker, so tập đường dẫn đã chuẩn hoá (canonical path; Archive Entry so theo Archive và đường dẫn bên trong) với từng Static Log Space đã có. Khớp thì kích hoạt Log Space đó và hiện thông báo có hành động "Make a new one", hành động này gọi lại đường tạo mới mà bỏ qua bước so.

### D10. Bookmark
Bookmark của Static Log Space nằm trong `SpaceEntry.bookmarks` theo dạng `kept_bookmarks::Saved` hiện có (đường dẫn và dòng), nên đọc lại được khi Log Space chưa đọc. `kept_bookmarks.rs` thu lại còn bước chuyển dữ liệu: nếu `spaces.json` chưa có và `bookmarks.tsv` có, gắn mỗi Bookmark vào Static Log Space đầu tiên có đúng tập file đó, rồi đổi tên `bookmarks.tsv` thành `bookmarks.tsv.migrated`.

## Risks / Trade-offs

- [Sidebar dài dần] → Đã có chống trùng (D9) và kéo thả; chưa có lưu trữ hay thư mục. Xem lại khi người dùng thấy nhiều.
- [Mở app tự kết nối SSH tới Device của tab đang xem] → Đúng như đã chọn; lỗi đi qua giao diện lỗi kết nối hiện có, không chặn các tab khác.
- [Trạng thái xem đổi nhiều chỗ khi chuyển tab, dễ sót một signal] → `ViewState` là một kiểu duy nhất với hàm `capture(w)`/`apply(w)`; test chuyển tab qua lại so từng trường.
- [Ghi `spaces.json` dở dang khi crash] → Ghi file tạm rồi rename.
- [Xoá nhầm Remote Copy đang dùng] → Chỉ xoá sau khi duyệt lại mọi Log Space còn lại, và chỉ trong thư mục của app.

## Migration Plan

1. Lần đầu chạy bản mới: không có `spaces.json` → app trống như hiện nay; nếu có `bookmarks.tsv`, Bookmark được gắn khi Log Space khớp được tạo lần đầu (giữ bản đọc một lần trong bộ nhớ cho tới khi gắn hết hoặc thoát).
2. Quay lại bản cũ: bản cũ bỏ qua `spaces.json`; Bookmark cũ vẫn còn trong `bookmarks.tsv.migrated` nếu cần đổi tên lại bằng tay.

## Open Questions

- Không còn câu hỏi về hành vi. Chi tiết hiện thực của `Space::open_named` với nguồn thiếu phụ thuộc `log_core::space_view`, sẽ xem khi làm task.
