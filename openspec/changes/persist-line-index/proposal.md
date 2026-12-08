## Why

Line Index chỉ nằm trong memory. Mỗi lần mở lại app, hay quay lại một Dormant Tab, mọi file của tab được index lại từ đầu. Trên file 376 MB, 3 triệu dòng, việc đó mất 0,44 s nếu file khoá được vào bộ đọc nhanh. Nếu không khoá được (JSON lines, định dạng lạ) thì mất 2,28 s. Thời gian tăng theo kích thước, nên một log 5 GB không khoá được phải chờ khoảng 30 s mỗi lần mở lại Project. Trong lúc đó Filter Values, số đếm và Time Histogram chưa đầy đủ.

Warm Tab của `memory-budget` chỉ giữ Line Index trong memory cho vài tab vừa rời. Nó không giúp khi mở lại app, hay khi tab đã bị đẩy ra khỏi Warm Tab Budget. `line-offset-index` đã để câu hỏi "có lưu Line Index xuống đĩa không" chờ số đo. Số đo đã có.

## What Changes

- **Index Cache trên đĩa.** Khi Indexing của một file xong, hệ thống ghi những gì Indexing dựng ra vào `<app data>/index-cache/` ở nền: Line Index, metadata của dòng, các cột Filter và độ rộng cột.
  - Chỉ ghi cho file đáng ghi: Indexing mất từ 1 s trở lên, hoặc file từ 64 MB trở lên. File nhỏ index lại nhanh hơn đọc cache.
  - Ghi atomic (file tạm rồi đổi tên). Ghi lỗi thì bỏ qua; view không bị ảnh hưởng.
- **Mở file từ Index Cache.** Khi mở một file (mở lại Project, chọn lại Dormant Tab), hệ thống tìm cache của file và so nó với file trên đĩa bằng Fingerprint, cách đang dùng để nhận ra rotate và truncate:
  - **Giống hệt**: view được dựng từ cache, không đọc lại text.
  - **Chỉ được ghi thêm**: dựng từ cache, rồi chỉ index phần ghi thêm, có tiến độ.
  - **Bị thay, cắt ngắn hoặc ghi đè**, hay cache hỏng, khác phiên bản, khác Log Format hoặc khác Detected Fields: bỏ cache, index lại từ đầu như hiện tại.
- **Áp dụng cho** file local (Static và Live Log Space) và Archive Entry đã giải nén ra `archive-cache/`. Remote File và Remote Command chưa nằm trong change này: Remote Cache có cách đồng bộ riêng.
- **Dọn cache:**
  - Cache của một file bị xoá khi file rời Log Space, hoặc khi Log Space bị xoá.
  - Lúc khởi động, app quét dọn cache không có Log Space nào trỏ tới, và cache không được mở quá 14 ngày, như `remote-cache/`.
  - Tổng dung lượng có giới hạn (mặc định 1 GB, chỉnh trong Settings). Khi vượt, bỏ cache của file lâu nhất chưa được mở.
  - Xoá thư mục `index-cache/` lúc nào cũng an toàn: app index lại.
- **Công tắc trong Settings** để tắt Index Cache. Tắt thì xoá cache đã có. Mặc định bật.

## Capabilities

### New Capabilities
- `index-cache`:
  - Lưu kết quả Indexing của file xuống đĩa và dựng view từ đó khi mở lại.
  - Kiểm cache với file trên đĩa trước khi dùng; chỉ index phần ghi thêm.
  - Kết quả dựng từ cache giống hệt index lại.
  - Dọn cache theo các quy tắc trên, và Settings bật/tắt, giới hạn dung lượng.

### Modified Capabilities
<!-- Không có: hành vi của Static/Live Log Space và Settings hiện có không đổi; requirement mới nằm trong `index-cache`. -->

## Impact

- **Code:**
  - `index/`: module mới `index/cache.rs` (ghi và đọc), cùng các hàm đọc và ghi cho `LineIndex`, `MetaTable`, `FilterIndex`, `FieldMaxChars`
  - `index/file.rs`: dựng `IndexedFile` từ cache, dùng `Fingerprint` và `changed_on_disk`
  - nơi bắt đầu Indexing của file trong `ui_model` (load file, Dormant Tab)
  - dọn cache lúc khởi động (cạnh `remote::cache::sweep`, `archive_cache`)
  - Settings
- **Dependency:** `crc32fast` (đã có trong `Cargo.lock`) để kiểm cache hỏng. Định dạng file là nhị phân tự viết, có phiên bản; không thêm thư viện serialize.
- **Đĩa:** khoảng 20–30 byte mỗi dòng, bằng memory của Line Index. File 3 triệu dòng tốn khoảng 70 MB cache.
- **Quyền riêng tư:** cache chứa giá trị cột của log (user id, host, path). Thư mục có quyền 0700 như `remote-cache/`, và bị xoá cùng Log Space.
