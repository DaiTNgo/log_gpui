## Context

ADR-0022 cho Log Space nhiều file đọc mọi file bằng Log Space's Log Format. Hôm nay:

- `Space::alone(i)` (`space.rs`) dựng Source File Shown Alone từ chính bản Log Space đã đọc (`self.reading`), giữ trong `alone: Vec<OnceLock<Arc<Space>>>`; `actions::show_file` gọi nó ở nền.
- Submenu "Log Format" trên dòng file gọi `log_format_ui::set_file_format` → `formats::choose_for(path, …)`: File's Own Log Format, toàn app theo path, và chỉ đọc lại các Log Space một file.
- `set_space_format` ghi `SpaceEntry.format` rồi `load_planned`; Live đi qua `live::set_format` (`ls.format`, `apply_format`).
- Live giữ File's Own Log Format theo tên (`format_key`, `live::file_format_changed`).
- `SpaceEntry` đã giữ dữ liệu theo từng file bằng vị trí trong `sources` (`names`, `part_views`).
- ⌘Z dùng `Undo` (`state.rs`); câu hỏi trên cửa sổ dùng card của `space_ask.rs`.

ADR-0029 và CONTEXT.md (Log Space's Log Format, Source File's Log Format, File's Own Log Format, Shown Alone) là nguồn quyết định.

## Goals / Non-Goals

**Goals:**
- Source File Shown Alone đọc bằng Source File's Log Format → File's Own → glob → Auto-detect.
- Chọn Log Space's Log Format hỏi "every" khi cần, một ⌘Z trả lại tất cả.
- Không đổi gì khi xem cả Log Space; nâng cấp không đổi gì người dùng thấy.

**Non-Goals:**
- Không đọc từng file bằng format riêng khi xem cả Log Space (ADR-0022 giữ nguyên phần đó).
- Không badge mới trên dòng file trong sidebar; dấu cảnh báo "phần lớn dòng không khớp" vẫn so với Log Space's Log Format.
- Không đổi cách glob và File's Own Log Format được lưu.

## Decisions

**1. Lưu: `SpaceEntry.file_formats: BTreeMap<usize, FormatChoice>`**, theo vị trí trong `sources`, như `part_views`; serde default rỗng. Bỏ một file thì bỏ mục của nó và dời các vị trí sau, cùng chỗ `names`/`part_views` đang được dời. Thay thế đã cân nhắc: khoá theo path — rejected vì Live và file trùng path trong một Log Space; vị trí là cách SpaceEntry đã làm.
- Live: `HeldSpace` giữ map theo `format_key()` của file (tên), được lưu cùng Live Log Space; `apply_format` không dùng nó (chỉ Shown Alone dùng).

**2. Chọn format cho một Source File: một hàm thuần trong `log_core::log_format`**, cạnh `space_format`: `alone_format(lib, source: Option<&FormatChoice>, own: Option<&LogFormat>) -> Option<&LogFormat>` — `source` nếu có (kể cả AutoDetect → None), không thì `own` (đã gồm glob qua `formats::format_for`). Dễ test, không cần GUI.

**3. `Space::alone(i)` nhận format.** `Space` giữ `alone_formats: Vec<Option<LogFormat>>` (đã giải theo Decision 2 khi dựng). Trùng `reading.format` → dựng như hôm nay từ bản đã đọc. Khác → dựng từ file bằng `parsed_along`/Indexing với format đó (dùng Line Index cache theo format), ở nền, có progress như mở file. Kết quả vẫn giữ trong `OnceLock` đến khi `Space` bị thay. Đổi Source File's Log Format của một file chỉ cần thay `Space` (load_planned), như các thay đổi format khác.
- Thay thế đã cân nhắc: hiện bản của Log Space trước rồi thay — rejected (view nhảy).

**4. Một hàm cho mọi lối đặt Log Space's Log Format**: `set_space_format(w, id, choice, every: Every)` với `Every::{Ask, Yes, No}`. Menu dùng `Ask`; MCP dùng `Yes`/`No` theo `every`. Hàm:
1. giải format mỗi Source File đang đọc khi Shown Alone; lấy danh sách file khác `choice`;
2. ghi Log Space's Log Format (như hôm nay) và đẩy một `Undo::Format { id, space: Option<FormatChoice>, files: BTreeMap<usize, FormatChoice> }` giữ giá trị cũ;
3. `Ask` và danh sách không rỗng → mở card; card "Use … for every file" gọi bước ghi `file_formats` và **cập nhật chính mục Undo vừa đẩy** (không đẩy mục thứ hai), để một ⌘Z trả lại cả hai.
- "Every" ghi `choice` cho mọi vị trí, kể cả `AutoDetect`.

**5. Card**: thêm `Ask::EveryFile { id, choice, files: Vec<(String, String)> }` vào `space_ask.rs`, cùng khung card Rename. Enter chọn **"Keep their formats"** (không ghi gì thêm), lựa chọn không đổi gì của các file; Esc và bấm ra ngoài cũng vậy. "Use ‹format› for every file" chỉ bằng bấm nút. Thay thế đã cân nhắc: Enter = every — rejected, Enter vô tình không được ghi đè format của nhiều file.

**6. Dòng file và "Use another…"**: `file_format_items` của dòng file trong Log Space nhiều file đổi sang `source_format_items(w, id, i)` gọi `set_source_format(w, id, i, choice)` (ghi `file_formats[i]`, Undo, load lại). Log Space một file giữ `file_format_items` → `set_file_format` (File's Own). `Origin` thêm `File(u64, usize)` cho editor mở từ chip khi Shown Alone; "Use another…" theo `Origin` gọi `set_source_format` hoặc `set_space_format`.

**7. Chip status bar**: `space_format(w)` khi `SharedSpace.part == Some(i)` trả format của `Space` alone đang hiện.

**8. Một file còn lại / Open in new Log Space**: `Space::open_in` với một path dùng `file_formats[0]` nếu có, rồi `own`. "Open in new Log Space" chép `file_formats[i]` sang SpaceEntry mới ở vị trí 0.

**9. Nâng cấp**: khi nạp SpaceEntry nhiều file không có trường `file_formats` (phân biệt với map rỗng bằng `Option`/`#[serde(default)]` + cờ phiên bản), điền mọi vị trí bằng `format` (Log Space's Log Format) rồi lưu lại.

**10. MCP**: `log_space.set_format` thêm `every: bool` vào `FORMAT_ARGS`; không `file` → `set_space_format(…, if every {Yes} else {No})`; có `file` trong Log Space nhiều file → `set_source_format`.

## Risks / Trade-offs

- [Shown Alone với format khác tốn một lần Indexing] → chạy nền với progress, dùng Line Index cache theo format, giữ đến khi Log Space đóng.
- [Dời vị trí `file_formats` khi bỏ/sắp file có thể lệch] → dùng đúng chỗ đang dời `names`/`part_views`, test bỏ file giữa.
- [Hành vi submenu dòng file đổi (BREAKING)] → ADR-0029 ghi lại; File's Own Log Format vẫn đặt được từ Log Space một file.
- [Phân biệt Log Space cũ với Log Space mới có map rỗng] → cần cờ rõ ràng; test nạp JSON cũ.
- [Bookmark/Marker theo dòng khi Shown Alone đổi format] → dòng không khớp vẫn là một hàng (rule 39), số dòng của file không đổi.

## Migration Plan

Nâng cấp theo Decision 9, một lần khi nạp. Không có rollback riêng: bản cũ đọc SpaceEntry mới sẽ bỏ qua trường lạ (serde), quay về hành vi ADR-0022.

## Open Questions

(none — mọi quyết định đã chốt ở ADR-0029)
