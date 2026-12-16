## 1. Chọn format cho một Source File (log_core)

- [x] 1.1 Thêm `alone_format(lib, source, own)` cạnh `space_format` trong `log_core::log_format`: Source File's Log Format (AutoDetect → None), không có thì `own`
- [x] 1.2 Unit test `alone_format`: có source, source là AutoDetect, không có source, format của source đã bị xoá khỏi thư viện

## 2. Lưu Source File's Log Format

- [x] 2.1 `SpaceEntry.file_formats: BTreeMap<usize, FormatChoice>` (serde default), dời/bỏ mục cùng chỗ `names`/`part_views` khi bỏ hay sắp file
- [x] 2.2 Nâng cấp: SpaceEntry nhiều file từ bản cũ (chưa có trường) điền mọi vị trí bằng `format`, rồi lưu lại; phân biệt với map rỗng của Log Space mới
- [x] 2.3 Live: `HeldSpace` giữ Source File's Log Format theo `format_key()`, lưu cùng Live Log Space, giữ qua kết nối lại
- [ ] 2.4 Test: lưu/nạp `file_formats`, bỏ file giữa dời đúng vị trí, nạp JSON cũ được điền bằng Log Space's Log Format

## 3. Source File Shown Alone đọc bằng format của nó

- [x] 3.1 `Space` giữ format giải sẵn cho từng file (`alone_format`), dựng trong `open_in` (Static) và Live
- [x] 3.2 `Space::alone(i)`: trùng `reading.format` → như hôm nay; khác → đọc file bằng format đó (Line Index cache theo format), giữ trong `OnceLock`
- [ ] 3.3 `actions::show_file`: đọc ở nền với progress, dòng hiện dần (rule 42); cột theo format của file
- [x] 3.4 Log Space còn một file đọc bằng `file_formats[0]` rồi File's Own Log Format
- [ ] 3.5 Test: Shown Alone với format khác đọc ra cột của format đó; cùng format dùng lại bản của Log Space; mở lại không đọc lại; còn một file dùng Source File's Log Format

## 4. Đặt Source File's Log Format

- [x] 4.1 `set_source_format(w, id, i, choice)`: ghi `file_formats[i]`, đẩy Undo, load lại; Live qua map theo tên
- [x] 4.2 Submenu "Log Format" trên dòng file của Log Space nhiều file dùng `source_format_items` (tick theo format đọc khi Shown Alone); Log Space một file giữ File's Own Log Format
- [x] 4.3 "Open in new Log Space" trên dòng file chép Source File's Log Format sang Log Space mới
- [ ] 4.4 Test: chọn trên dòng file không đổi khi xem cả Log Space, không đổi File's Own Log Format; Open in new Log Space mang format sang

## 5. Chọn Log Space's Log Format và hỏi "every"

- [x] 5.1 `Undo::Format { id, space, files }` và cách ⌘Z trả lại cả Log Space's Log Format lẫn `file_formats` (Static và Live)
- [x] 5.2 `set_space_format(w, id, choice, Every::{Ask, Yes, No})`: tính danh sách file đọc riêng khác `choice`; ghi format Log Space; đẩy một mục Undo
- [x] 5.3 Card `Ask::EveryFile` trong `space_ask.rs`: tối đa ba file cùng format, "and N more", "Keep their formats" (Enter/Esc/bấm ngoài) và "Use ‹format› for every file"; không hiện khi danh sách rỗng
- [x] 5.4 "Every" ghi `choice` (kể cả AutoDetect) cho mọi vị trí và cập nhật chính mục Undo vừa đẩy
- [ ] 5.5 Test: every ghi mọi file, Keep giữ nguyên, không hỏi khi không cần, Auto-detect được ghi rõ, một ⌘Z trả lại tất cả, file thêm sau không nhận

## 6. Chip status bar và trình soạn

- [x] 6.1 Chip Log Format hiện format của Source File Shown Alone khi `part` là Some
- [x] 6.2 `Origin::File(id, i)`: dòng đầu trình soạn ghi file đọc riêng bằng format này trong Log Space; "Use another…" gọi `set_source_format`
- [ ] 6.3 Test: chip theo Shown Alone; "Use another…" từ Shown Alone không đổi Log Space's Log Format

## 7. MCP

- [x] 7.1 `log_space.set_format` thêm `every` (mặc định false) vào `FORMAT_ARGS`; không `file` → `Every::Yes/No`; có `file` trong Log Space nhiều file → `set_source_format`
- [ ] 7.2 Test lệnh MCP: `every` true/false, `file`, không hiện card

## 8. Tài liệu

- [x] 8.1 Kiểm lại CONTEXT.md và ADR-0029 khớp với cài đặt cuối cùng (tên nút, Enter/Esc)
