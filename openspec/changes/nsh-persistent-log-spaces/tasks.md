## 1. Mô hình: Log Space đã lưu và tab đang mở

- [x] 1.1 Thêm `SourceSpec`, `ViewState`, `SpaceEntry` (D1, D3) với serde; test round-trip JSON cho từng loại nguồn
- [x] 1.2 Tách `Ws::spaces` thành `spaces: Vec<SpaceEntry>` và `tabs: Vec<TabRef>`; sửa `open_space_as`/`load_space` ghi vào `SpaceEntry` và mở một `TabRef`
- [x] 1.3 Tab bar đọc `tabs`, sidebar đọc `spaces`; `activate` dựng `SharedSpace` từ `SpaceEntry.loaded`, đọc lần đầu nếu chưa có (D2)
- [x] 1.4 Tách `close_space` thành `close_tab(index)` (thả `loaded` khi tab cuối của Log Space đóng) và `remove_space(id)`; ✕, ⌘W, Close Others/All dùng `close_tab`; test: đóng tab thì Log Space còn trong `spaces`

## 2. Trạng thái xem theo Log Space

- [x] 2.1 `ViewState::capture(w)` và `ViewState::apply(w)` cho Search Expression, regex, Filter, Highlights, Focus Tab, chế độ xem, `cols`, `det_cols`, Log Name Column
- [x] 2.2 `activate` lưu trạng thái của tab rời đi và áp trạng thái của tab tới; File View có `ViewState` riêng
- [x] 2.3 Test: Filter trên "Payment", chuyển sang "Auth" thấy mọi dòng, chuyển lại vẫn có Filter

## 3. Lưu và khôi phục

- [x] 3.1 Ghi `spaces.json` (D4): file tạm rồi rename, gom 500 ms, ghi khi thoát; JSON hỏng thì đổi tên thành `.bad` và báo một lần
- [x] 3.2 Khởi động: đọc `spaces.json`, dựng sidebar và các tab Dormant đúng thứ tự, kích hoạt và đọc tab đang xem lúc thoát
- [x] 3.3 Test (nsh-testing): tạo hai Log Space, ba tab, thoát rồi mở lại → đúng sidebar, đúng tab, chỉ tab đang xem được đọc

## 4. Remove có Undo và dọn dữ liệu

- [x] 4.1 Bỏ `Ask::Remove` và hộp thoại; menu sidebar và palette "Remove Log Space" gọi `remove_space`; palette "Close Log Space" đổi thành "Close Tab"
- [x] 4.2 `Undo::RemoveSpace` (D5): trả Log Space về đúng chỗ cùng tab, File View và Bookmark; test ⌘Z
- [x] 4.3 Dọn Remote Copy và archive cache khi thông báo Undo đóng hoặc khi thoát, theo tham chiếu (D6); test: dùng chung thì không xoá, Undo trước khi dọn thì còn đọc được

## 5. Sidebar

- [x] 5.1 Tên mờ cho Log Space không có tab; chấm xanh cho Live Log Space đang kết nối
- [x] 5.2 Kéo thả để đổi thứ tự Log Space, lưu vào `spaces.json`
- [x] 5.3 Bấm Log Space chưa mở thì mở tab; đã mở thì kích hoạt tab đó

## 6. File thiếu

- [x] 6.1 Mở từng nguồn riêng; nguồn không tìm thấy thành file rỗng có cờ `missing` thay vì làm hỏng cả Log Space (D7)
- [x] 6.2 Archive Entry không còn trong cache: giải nén lại từ Archive nếu Archive còn
- [x] 6.3 Nhãn "Missing" trên sidebar cùng "Locate…" và "Remove from Log Space"; test Locate giữ chỗ của file

## 7. Live Log Space

- [x] 7.1 Đóng tab cuối: ngừng đọc, bỏ Remote Cache, trả Device khi không còn tab nào dùng (D8)
- [x] 7.2 Mở lại từ `SourceSpec`: kết nối lại, đọc từ Starting Time, Live Glob theo file khớp lúc đó, giữ trạng thái stopped; file Gone không được lưu
- [x] 7.3 Khởi động với tab đang xem là Live: tự kết nối, lỗi thì hiện Retry; test với sshd local theo `project-remote-live-log-testing` khi được yêu cầu
  - Ghi chú: `live::reopen` chỉ cần `SpaceEntry` (không cần trạng thái Live trong bộ nhớ). Test (`tests/live.rs`) chạy trên `FakeRemote`; đường SSH thật (kết nối lại, `start_time` cho `RemoteFileSource`, Retry khi Device không tới được lúc khởi động) chưa test với sshd. Remote Cache của log_nsh là các dòng giữ trong bộ nhớ (`LiveSpace`), bỏ khi dừng; chưa có cache trên đĩa. File do Live Glob mang vào không được lưu thành `RemoteFile` riêng.

## 8. Chống trùng và Bookmark

- [x] 8.1 Thả file hoặc picker vào Log Space mới: so với Static Log Space đã có (D9), mở cái đã có kèm "Make a new one"; test cả hai nhánh
- [x] 8.2 Bookmark của Static Log Space lưu trong `SpaceEntry.bookmarks`; Live không lưu
- [x] 8.3 Thu `kept_bookmarks.rs` còn bước chuyển `bookmarks.tsv` một lần (D10); cập nhật `tests/kept_bookmarks.rs`

## 9. Tài liệu

- [x] 9.1 Sửa `CONTEXT.md` theo mục Domain changes của proposal (Log Space, Pinned Tab, Gone, Dormant Tab)
- [x] 9.2 Sửa comment đầu file `kept_bookmarks.rs` và `state.rs` theo mô hình mới
