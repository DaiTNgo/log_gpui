## Why

Trong `log_nsh`, thanh tab và sidebar Log Spaces đọc chung một danh sách (`Ws::spaces`), và nút ✕ của tab gọi `close_space`. Vì vậy tắt tab là xoá luôn Log Space, và khởi động lại app thì không còn Log Space nào. Người dùng đã gom file vào một Log Space, đặt Filter, Bookmark, thì mất hết chỉ vì đóng một tab. Spec `log-space` (và bản `log_gpui`) vốn tách tab khỏi Log Space; bản nsh đang lệch khỏi mô hình đó.

## What Changes

- Tab chỉ là "Log Space hoặc File View đang mở". ✕ trên tab và lệnh "Close Tab" chỉ đóng tab; Log Space vẫn ở sidebar. Lệnh palette "Close Log Space" đổi thành "Close Tab".
- Sidebar liệt kê mọi Log Space: Log Space chưa có tab hiện tên mờ, Live Log Space đang kết nối có chấm xanh. Bấm vào thì mở tab hoặc chuyển sang tab đã có. Thứ tự theo lúc tạo (mới ở dưới), kéo thả để sắp lại.
- Remove Log Space chỉ từ sidebar (chuột phải) hoặc palette, **không hỏi xác nhận**, thay bằng thông báo có Undo. **BREAKING** so với spec cũ ("sau khi người dùng xác nhận"). Remove đóng các tab và File View của nó và bỏ Bookmark của nó; Undo đưa lại tất cả.
- Remote Copy và Archive Entry trong archive cache mà không còn Log Space nào dùng được xoá khi hết Undo (thông báo đóng) hoặc khi thoát app. File gốc không bao giờ bị đụng.
- Log Space được lưu qua lần khởi động: tên, loại, danh sách file (file local, Archive Entry, Remote Copy, Remote File và Live Glob kèm Device và Starting Time), thứ tự file, công tắc Log Name Column, Filter, Highlights, các Focus Tab và Search Expression, chế độ xem, và Bookmark (trừ Bookmark của Live Log Space). Không lưu vị trí cuộn và dòng đang chọn.
- Khởi động lại: các tab lúc thoát (cả File View) mở lại ở dạng Dormant; tab đang xem được đọc ngay, kể cả khi là Live Log Space (tự kết nối, lỗi thì hiện Retry).
- Đóng tab của Live Log Space: ngừng đọc, bỏ Remote Cache, trả kết nối Device nếu không còn tab nào dùng. Mở lại: kết nối lại và đọc từ Starting Time; file đã Gone không quay lại; Live Glob đọc theo các file khớp lúc đó.
- File không còn khi mở lại: Log Space vẫn mở; file thiếu được đánh dấu "Missing" với "Locate…" và "Remove from Log Space". Archive Entry thiếu trong cache thì được giải nén lại nếu Archive còn.
- Thả hoặc mở đúng các file của một Static Log Space đã có thì mở Log Space đó (thông báo "Opened the existing Log Space X" kèm "Make a new one") thay vì tạo bản trùng.
- Bookmark lưu cùng Log Space. Cơ chế ráp Bookmark theo đường dẫn file (`kept_bookmarks`, `bookmarks.tsv`) bị bỏ; Bookmark cũ được chuyển một lần vào Log Space đầu tiên có đúng các file đó.

Ngoài phạm vi:
- Không thêm việc chuyển Project trong `log_nsh`: danh sách Log Space là một danh sách chung của app.
- Không đổi `log_gpui`.

## Domain changes

- **Pinned Tab**: "It is kept across restarts" không còn là điểm riêng của Pinned Tab: mọi tab được giữ qua lần khởi động. Pinned Tab chỉ còn khác ở chỗ đứng đầu và không bị Close Others/All.
- **Gone**: giữ nguyên ý (không quay lại khi mở lại), đổi "when the Project is reopened" thành "when its Log Space is opened again".
- **Log Space**: thêm câu "It stays in the sidebar when its tabs are closed and across restarts, until it is removed."
- **Dormant Tab**: thêm trường hợp tab được mở lại lúc khởi động.

## Capabilities

### New Capabilities
- `log-space-persistence`: Log Space sống tách khỏi tab và qua lần khởi động; khôi phục tab, file thiếu, dọn dữ liệu app tự làm ra khi Remove, chống tạo trùng khi thả file.

### Modified Capabilities
- `log-space`: "Xóa Log Space" đổi từ xác nhận sang Undo; "Sidebar Log Space" thêm trạng thái mở/chưa mở và kéo thả; "Tab theo view" thêm đóng tab không xoá Log Space; "Thả file vào cửa sổ tạo Static Log Space" thêm mở Log Space đã có.
- `bookmark`: "Bookmark giữ dòng, không giữ bản sao" nói rõ Bookmark thuộc Log Space, mất khi Remove và quay lại khi Undo; Bookmark của Live Log Space không được giữ qua lần khởi động.
- `live-log-space`: thêm yêu cầu đóng và mở lại tab của Live Log Space.

## Impact

- `crates/log_nsh/src/state.rs`: tách `spaces` (mọi Log Space, có thể chưa đọc) khỏi danh sách tab; `close_space` thành `close_tab` và `remove_space`.
- `crates/log_nsh/src/tab_bar.rs`, `left_dock.rs`, `palette_ui.rs`, `space_ask.rs`: Close Tab, Remove có Undo, sidebar mờ/chấm/kéo thả.
- Trạng thái xem đang là signal chung của cửa sổ (`query`, `fh`, `fp`, `cols`…): phải lưu và trả lại theo từng Log Space khi chuyển tab.
- `crates/log_nsh/src/kept_bookmarks.rs`: thay bằng Bookmark trong bản lưu Log Space, cộng bước chuyển dữ liệu cũ.
- `crates/log_nsh/src/live/`: tách "đóng tab" khỏi "bỏ Live Log Space"; mở lại từ bản lưu.
- `crates/log_nsh/src/archives.rs` và nơi giữ Remote Copy: dọn theo tham chiếu.
- File mới trong thư mục config: `spaces.json`.
- `CONTEXT.md`: các mục ở Domain changes.
