## Context

Live Log Space hiện gắn với đúng một nơi: các file local, hoặc Remote File/Remote Command trên một Device (spec `live-log-space`, L22). Kết nối, Remote Cache, Break "disconnected", status bar "Live · prod-2", và Terminal của space đều dựa vào giả định này. L8 nói thời gian từ các Device được so như được ghi, không chỉnh lệch giờ. Khi gộp nhiều Device, đồng hồ các máy lệch nhau vài trăm ms tới vài giây là chuyện thường, nên thứ tự "gửi rồi mới nhận" có thể bị đảo. Tempo cũng khuyên nới cửa sổ ±2s quanh một span vì lý do này.

Quyết định liên quan cùng ngày: giữ tab strip; chỉ tab đang mở mới đọc (rule 44), Watch là lựa chọn chủ động (change `live-tab-watch`).

## Goals / Non-Goals

**Goals:**
- Một Live Log Space theo file, glob và lệnh trên nhiều Device, trên một dòng thời gian.
- Người dùng sửa được lệch giờ giữa các Device bằng tay, thấy rõ dòng nào đã chỉnh, và xem lại được giờ gốc.
- Mỗi Device kết nối, rớt và nối lại độc lập.

**Non-Goals:**
- Tự đoán độ lệch giờ (căn theo một request ID): cần Follow ID, đã gác lại.
- Chỉnh timezone.
- Chạy lệnh trên máy này (Local Command đã bị bỏ ngày 2026-12-15).

## Decisions

1. **Đơn vị là source, không phải space.** Mỗi source (Remote File, Live Glob, Remote Command) mang Device của nó. Space giữ một bảng Device → { kết nối, độ lệch giờ }. Thay cho: mỗi Device một Live Log Space rồi "ghép view" — cách đó giữ nguyên code cũ nhưng mất Filter, Bookmark, Search chung.
2. **Một kết nối cho mỗi Device, dùng chung giữa các space.** Đã có: L29 và hub kết nối theo Device. Space chỉ tham chiếu; đóng tab cuối cùng dùng một Device thì trả kết nối như requirement "Đóng và mở lại tab" đang nói.
3. **Độ lệch giờ thuộc về cặp (Live Log Space, Device)**, không thuộc Device. Cùng một máy có thể cần độ lệch khác nhau trong hai space so với các máy khác nhau. Lưu theo space, giữ qua lần khởi động lại.
4. **Cộng độ lệch lúc xếp dòng, không sửa thời gian đã parse.** Giá trị TIMESTAMP gốc giữ nguyên trong Line Index; chỉ khoá sắp xếp của dòng thời gian, Time Range, Go to Time và Time Delta dùng thời gian đã chỉnh. "Giờ như trong file" chỉ đổi cách hiển thị và xếp lại theo giờ gốc. Đổi độ lệch thì xếp lại dòng thời gian của space (giống thêm/bỏ file).
5. **Bước 100 ms, khoảng ±1 giờ.** Đủ cho lệch NTP thường gặp; lệch hơn 1 giờ gần như chắc là timezone, ngoài phạm vi.
6. **Tên gợi ý `file@Device` chỉ khi trùng tên.** Giữ quy tắc tên hiện có (tên đã có thì thêm số) nhưng ưu tiên hậu tố Device vì nó nói được nhiều hơn "app 2.log".
7. **Terminal chạy trên Device của dòng đang chọn.** Khi không có dòng chọn, hỏi một lần, nhớ lựa chọn cho Terminal đó. Thay cho: một Terminal cho mỗi Device (Bottom View sẽ có nhiều Terminal, trái với "exactly one Terminal").
8. **File local trộn được với file trên Device** (sửa ngày 2026-12-15). Ban đầu change này giữ "không trộn local với Device". Quyết định mô hình Device ngày 2026-12-15 (`docs/research/devices-sources-commands-concept-model.md` §11) đưa máy này vào làm một nơi như Device ("This Computer"), nên không còn lý do tách. Nhu cầu thật: output của `flutter run` ghi ra file trên máy này, cạnh log backend trên server và Browser Console, trên một timeline. File local được nhóm dưới nơi "this computer", có độ lệch giờ như một Device. Terminal không chạy lệnh trên máy này: dòng của file local không chọn nơi chạy, và space chỉ có file local không có Terminal.

## Risks / Trade-offs

- [Nhiều kết nối cùng lúc khi mở tab] → chỉ tab đang mở đọc (rule 44); các Device kết nối song song, mỗi cái có trạng thái riêng trên Sources.
- [Xếp lại dòng thời gian khi đổi độ lệch tốn thời gian với space lớn] → chạy nền như đổi Log Format (rule 42), view vẫn đọc được; nút −/+ gom các lần bấm liên tiếp.
- [Bookmark và Marker gắn theo dòng, không theo thời gian] → không bị ảnh hưởng khi thứ tự đổi.
- [Session cũ có một Device cho cả space] → khi đọc, gán Device đó cho mọi source, độ lệch 0.
- [Người dùng quên đã đặt độ lệch] → độ lệch khác 0 luôn hiện cạnh TIMESTAMP và trong Sources.

## Code assumptions (task 1.1)

Kết quả đọc code ngày 2026-12-15 (số dòng sẽ lệch khi các agent khác sửa; dùng tên hàm để tìm). Mỗi dòng: chỗ nào, nó giả định gì, task nào sửa. Hiện trạng chung: mỗi `LiveFile` (`live/held.rs:97`) **đã** mang `device` và `lost` riêng, mỗi `SourceSpec` trong `saved.rs` **đã** mang `device` riêng, và file local đã là một "Device" tên `LOCAL_DEVICE` ("This Mac", `os_words.rs:14`); thứ còn thiếu là bảng Device → độ lệch giờ và mọi chỗ coi "Device của space" là một giá trị.

### Mô hình và lưu (task 2.x)

- `log_core/src/workspace/log_space.rs:547` `LogSpace::device(except)`: trả Device duy nhất của space (Remote File hay Live Glob đầu tiên). Chỉ test gọi nó. Sửa: task 2.1 (thành danh sách Device của space, hoặc bỏ).
- `log_core/tests/log_space_device_test.rs:1` `a_log_space_names_its_one_device`: test của L22. Sửa: task 2.1, 5.1.
- `crates/log_nsh/src/live/held.rs:618` `LiveSpace` (và `Info`, `FileInfo` ở `live/mod.rs:104,125`, `info_of` :993): chỉ có danh sách `files`, không có bảng Device → { độ lệch giờ }. Sửa: task 2.1.
- `log_nsh/src/saved.rs` `SpaceEntry` (:373) và `SourceSpec`: `sources` có Device của từng source nhưng không có độ lệch giờ; không có `deny_unknown_fields` nên thêm trường mới với `#[serde(default)]` đọc được session cũ. Sửa: task 2.2.
- `log_core/src/timeline.rs:68` `merge` (doc "compared as written, no timezone conversion"), `log_core/src/space_view.rs:316` `merge_by_meta` (`index::view_rows::Merger` so `ts_us` của `LineMeta`), `filter_index.rs:612` `build_merged(.., effective_ts)`: thời gian so như ghi trong file, chưa có chỗ cộng độ lệch (L8). Sửa: task 2.3.

### Kết nối (task 3.x)

- `log_core/src/live/supervisor.rs:62` (`hub.session_with(live.server_id())`): mỗi source đã có supervisor riêng và hub chia kết nối theo Device, nên đây không phải giả định "một Device"; chỉ cần kiểm tra ở task 3.1 (có thể không phải đổi code).
- `live/mod.rs` `stop` (:531), `let_go` (:553), `let_go_lines`, `sources_devices` (:594), `uses_device` (:620): đã làm việc trên tập Device của space và trả kết nối từng Device. Task 3.1 chỉ kiểm tra lại.
- `live/held.rs` `LiveFile` (`lost`, :544-559 Break "connection lost"), `take_sign_ins` (:~995): Break và sign-in đã theo từng file. Task 3.2 chỉ cần test với Device giả.
- `live/new_lines.rs` (`look`, `look_on`): đã gom theo (Device, path), một lượt `stat_many` mỗi Device. Không phải sửa.
- `live/mod.rs` `reopen` (:483): gom source theo Device rồi gọi `follow_with(.., Some(id), ..)` cho từng Device, chạy được nhờ chỗ kiểm tra bên dưới; xem Migration Plan. Sửa: task 3.1 (và hết lỗi khi bỏ kiểm tra ở 4.1).

### Giao diện và lệnh (task 4.x)

Chỗ chặn thẳng (từ chối khi thêm file của Device khác), sửa ở task 4.1:

- `live/mod.rs:340` `follow_open`: "{space} follows files on {X} only: follow {Y}'s files in a new Live Log Space"; cũng là chỗ đặt tên mặc định `numbered(shown_device_here(device))` (:351), cần tên `file@Device` khi trùng (4.1).
- `live/browser.rs:117` `open`: cùng kiểm tra cho tab Browser Console. Spec chưa nói Browser Console có trộn với Device khác không; xem Open Questions.
- `live/edit.rs`: `check` kiểu Editing::File (:451), Editing::Glob (:487), `move_file` (`mixed`, :557), `edit_glob` (`mixed`, :623): từ chối đổi/di chuyển file sang Device khác khi space còn file khác ("follows files on … only"). Sửa: 4.1 và 4.2 (Sources sửa từng mục).
- `live/picker.rs:750` `into_opts` (dòng :754 `opt_off("… (Live on X)", "Follows files on another Device")`): mờ mọi space có Device khác; `live/picker.rs:335` `reopen_glob` theo glob vào `Some(id)` nên hết lỗi khi bỏ kiểm tra. Sửa: 4.1.
- `picker_ui.rs:210` `into_ok` (Follow file local chỉ vào Live Log Space có `device_of == LOCAL_DEVICE`) và :259 (gợi ý "Live on X"): sửa 4.1 (file local trộn được).
- `space_cmds.rs:130` (lệnh/MCP mở file local vào Live Log Space: chỉ chấp nhận space không có Device hoặc `LOCAL_DEVICE`, nếu không "cannot follow files of this computer"); `live/mod.rs:279` `follow_local` (doc "one that follows this computer"): sửa 4.1.
- `devices/cmds.rs:381` (MCP follow tab Browser, `space` phải là space của Device đó, "is not a Live Log Space of {d}") và `devices/browser.rs:439` `spaces_of` ("Live Log Spaces that follow this Device (to read into)", so `device_of == Some(device)`): sửa 4.1 (đổi thành "space có theo Device này").
- `live/mod.rs:1487` (MCP follow `paths`: Device lấy từ `device_of(id)`, không có tham số Device) và `:1588` `follow_other_in` (mở bộ chọn sẵn trên "Device của space" rồi `pk.into`): sửa 4.1 và 4.2 ("Add source…" mở bộ chọn với space được chọn sẵn, Device do người dùng chọn).

Chỗ hiển thị "một Device" (4.3):

- `live/mod.rs:215` `sidebar` (tooltip "N files on {a}, {b}", `on.dedup()` chỉ bỏ trùng liền kề, nên Device xen kẽ sẽ lặp tên).
- `live/ui.rs:286` `state_text`: "Live · {Device của file đầu}", "Reconnecting {Device của file đầu mất kết nối}", và :298 trạng thái của file đầu khi không file nào live. Sửa theo quy tắc tối đa hai tên / "3 Devices" và "Reconnecting <Device>" (3.2, 4.3).
- `live/ui.rs:322-337` `menu_items`: "Open Device" chỉ cho `files.first()`. Sửa 4.2 (theo từng mục trong Sources).
- `live/mod.rs:~1277` `clear` ("… on {Device của file đầu}") và `:~1266` `remove_file` (`device_of`): thông báo ghi một Device. Sửa 4.3 (ghi theo file/mục đã xoá).
- `live/ui.rs:136-194` (các strip "older lines are on {f.device}") và `left_dock.rs:259` (cột Device mỗi file) đã theo từng file; không phải sửa.

Terminal (4.4):

- `terminal.rs:81` `device_of` và `Term::new` (:250, `device: computed(..)`): Device của Terminal là Device của `files.first()`; `w.term.device` rồi đi vào `server` (:705, `!` chạy trên "Device mà space theo, một Device duy nhất"), `spec_here` (Device Variables) và tiền tố prompt. Sửa: tính theo dòng chọn hoặc hỏi và nhớ lựa chọn; file local không chọn nơi chạy; space chỉ có file local không có Terminal.
- `palette_ui.rs:596`: Terminal có sẵn hay không dựa vào `device_of(id)` có Shell. Sửa 4.4.
- `mcp/term.rs:77` `device_for`: ngoài `args.device`, Device của lệnh MCP là `device_of(space)`. Với nhiều Device chưa có quy tắc cho agent (không có "dòng đang chọn" đáng tin); xem Open Questions.
- `commands/run.rs`, `devices/cmds.rs` (chạy từ Commands dock) không dùng Device của Log Space; không phải sửa.

Test cũ khẳng định L22 (cập nhật ở 5.1): `log_nsh/tests/live.rs:344` ("those of another Device are dimmed", `has(.., "prod-2 2 (Live on prod-2)")`) và test của `LogSpace::device` ở trên.

## Migration Plan

Đọc session cũ như trên; không cần chuyển dữ liệu. `SpaceEntry` không có `deny_unknown_fields` và mọi trường mới sẽ có `#[serde(default)]`, nên file `spaces.json` cũ đọc được, và độ lệch thiếu nghĩa là 0.

**Kết quả task 1.2 (bản hiện tại đọc session có source trên hai Device thế nào).** Session đọc được (không lỗi parse: `sources` là danh sách `SourceSpec`, mỗi mục có Device riêng) và Live Log Space mở ra, nhưng chỉ theo Device của source đầu tiên; mọi source của Device khác bị bỏ qua, kèm một thông báo:

- `live/mod.rs` `reopen` gom `RemoteFile`/`RemoteCommand` theo Device (theo thứ tự xuất hiện trong `sources`) rồi gọi `follow_with(w, device, what, Some(id), None, false)` cho từng Device. Lần gọi đầu tạo `Info` đồng bộ (`follow_open` → `tick_space(first)` → `take_in` → `show_info`), nên với Device thứ hai `device_of(w, id)` đã trả Device đầu và `follow_open` từ chối: `w.say("{space} follows files on {Device đầu} only: follow {Device hai}'s files in a new Live Log Space")`, trả `None`. Tức Device đầu theo thứ tự `sources` thắng.
- Live Glob của Device khác (`picker::reopen_glob`, chạy nền) và Browser Console (`browser::start_sources`, `open`) đi qua cùng kiểm tra, nên bị từ chối tương tự. Nếu chỉ có Live Glob trên hai Device thì Device nào liệt kê xong trước thắng. `reopen_glob` vẫn có thể gọi `watch_glob` khi space đã live, nên glob bị từ chối có thể vẫn được theo dõi tiếp và mỗi file mới của nó lại bị từ chối (cần kiểm tra khi làm 4.1).
- Các source bị bỏ qua **không bị xoá** khỏi `SpaceEntry.sources` (`reopen` truyền `keep = false`, không có chỗ ghi lại danh sách từ file đang đọc), nên bản mới đọc lại đủ. Source `SourceSpec::Local`/`ArchiveEntry`/`RemoteCopy` trong Live Log Space bị `reopen` bỏ qua (`_ => continue`); file local của Live Log Space đã được lưu là `RemoteFile` với Device `LOCAL_DEVICE`, nên không bị ảnh hưởng.

Hệ quả cho rollback: không có rollback riêng. Session mới có nhiều Device mở bằng bản cũ sẽ chỉ theo Device đầu và hiện thông báo trên, không mất dữ liệu; độ lệch giờ lưu ở trường mới bị bản cũ bỏ qua và có thể bị ghi đè khi bản cũ lưu lại `spaces.json` (serde của bản cũ không giữ trường lạ). Nếu cần giữ độ lệch qua bản cũ thì đó là rủi ro đã biết, không xử lý.

## Open Questions

- Remote Command như `adb logcat` trên hai Device: dòng của Stream khác nhau có cần cột Stream ghi cả Device không?
- Có cần hiện độ lệch giờ trong Inspector của dòng không, hay ô TIMESTAMP là đủ?
- Tab/URL Pattern của Browser Console (`live/browser.rs` `open`) có được trộn với file của Device khác không? Spec chỉ nói Remote File, Live Glob, Remote Command và file local; hiện chỗ chặn ở `open` giống `follow_open`. (Từ task 1.1)
- Terminal Command qua MCP (`mcp/term.rs` `device_for`) trong space nhiều Device: agent không có "dòng đang chọn" đáng tin, nên bắt buộc `device` hay hỏi? Spec chỉ nói Terminal của người dùng. (Từ task 1.1)
