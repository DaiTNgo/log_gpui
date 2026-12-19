## Context

Quyết định 2026-12-15 (`docs/research/devices-sources-commands-concept-model.md` §11): This Computer là một nơi chỉ đọc file; app không chạy lệnh trên máy này; output của chương trình được người dùng ghi ra file trong terminal của họ rồi app Follow file đó.

Hiện trạng trong code:

- Bộ chọn Open (⌘O, `picker_ui.rs`) quyết định máy này hay Device theo chữ gõ (`state.rs` `pk_go`, `picker::is_local`). Phần máy này có "Browse this Mac…" (bản đầu còn dòng `~/`, bỏ 2026-12-19; danh sách file trong app đi bằng ô đường dẫn) (hộp Open của hệ điều hành qua `nsh_core::file_dialog::OpenDialog`, `state.rs` `browse_mac`). "Browse this Mac…" luôn gọi `open_new_space`, tức luôn Static. Follow local đi qua công tắc `pk.opt.follow_local` → `live::follow_local` → `LocalFileSource`.
- `pk_targets` chỉ nhận file đã có. `LocalFileSource::run` (`log_core/src/live/local.rs`) đã chờ file chưa có (`Status(WaitingForFile)`, thăm dò khoảng 250 ms) và đọc từ offset 0 khi file xuất hiện; cắt ngắn gửi `Break{Truncated}`.
- Dòng đến dưới dạng `Vec<String>` (`SourceEvent::Append`), không mang giờ. `LineParser::parse` biến dòng không có giờ thành Continuation Line; `LineMetas::push` cho nó `cur_ts`, hoặc `NO_TIME` khi file chưa có giờ nào; `space.rs` xếp `NO_TIME` sau mọi dòng. Chỉ Browser Console có giờ lúc đến (`browser_console.rs` `event_ms`), và nó ghi giờ vào text của dòng.
- Text được giải mã UTF-8 (`from_utf8_lossy` trong `live/splitter.rs`, `index/indexing.rs`); không nhận BOM.
- Không còn code chạy lệnh local để đọc log (`live/mod.rs` trả lỗi "This Mac runs no commands as a log"). Terminal không chạy trên máy này.

## Goals / Non-Goals

**Goals:**
- Người dùng Follow file của máy này bằng cách quen thuộc (Open Files).
- Đọc output của `flutter run`, `cargo run`, `npm run dev` qua file, xen đúng thời gian với log khác.
- Không hiện rác khi file là UTF-16.

**Non-Goals:**
- Chạy lệnh trên máy này (Local Command, Device Shell, Terminal).
- Link "cùng máy", Browser Device nằm dưới This Computer (change `device-machine-link`).
- Trộn file local với file trên Device (change `multi-device-live-space`).
- Giải mã nội dung UTF-16.

## Decisions

1. **Máy này không có dòng trong dock Devices (2026-12-16).** Bản đầu có một dòng dựng sẵn "This Computer" ở đầu dock; người dùng thấy không cần, vì Open Files đã đủ để xem log trên máy này, và dock Devices dành cho các Device đã lưu. Dòng đó, menu chuột phải và cách bấm của nó đã bị bỏ. Khi `device-machine-link` làm sau, cách vẽ Browser Device chạy trên máy này sẽ được quyết định lại ở đó.
2. **Follow local đi qua bộ chọn Open có sẵn, ở phần máy này, công tắc Follow.** Dùng lại bộ chọn thay vì một hộp mới: bộ chọn đã có chọn đích Log Space, glob, Recent Opens. "Browse this Mac…" đổi theo công tắc: Follow thì gọi đường Follow local với các đường dẫn đã chọn, Open thì `open_new_space` như cũ.
3. **Follow file chưa có đi thẳng vào đường Follow local; không có hộp riêng cho chương trình (2026-12-19).** Bản đầu có hộp "Follow output of a program…" hiện lệnh mẫu `tee`. Nó bị bỏ vì trùng với Terminal… (chạy chương trình trong shell của Log Space, output là log), còn "ghi ra file rồi Follow file" chỉ là đường vòng. `LocalFileSource` vẫn chờ file chưa có và tab ghi "Waiting for <đường dẫn>" (`program_log::waiting_text`). Hệ quả: bộ chọn chỉ nhận file đã có (`pk_targets` cần `is_file`), nên không còn cách Follow một file chưa tồn tại từ UI; chương trình phải sống lâu hơn app thì người dùng tự chạy `… | tee -a <file>` ngoài app, đợi file có rồi mới Follow. Muốn lại cách Follow-trước-khi-có thì cho `pk_targets` nhận đường dẫn tuyệt đối chưa có khi công tắc ở Follow.
4. **Arrival Time chỉ cho Local Live File đang Follow mà không có timestamp nào.** Quyết định một lần cho mỗi Generation, ở lô dòng đầu tiên: có dòng nào có giờ theo Log Format thì theo luật cũ (Continuation Line, giờ đầu tiên của file); không có thì dùng Arrival Time cho cả Generation. Thay cho: áp Arrival Time cho mọi dòng không có giờ — sẽ tách stack trace khỏi dòng cha trong file có timestamp.
5. **Giờ đến đi cùng lô dòng, không ghi vào text.** `SourceEvent::Append` mang thêm một giờ (ms) cho cả lô, lấy lúc `LocalFileSource` đọc được lô đó. Lô đầu tiên lúc bắt đầu Follow mang giờ bắt đầu Follow. Text giữ nguyên (ADR-0007: Parsed View hiện text đã lưu), khác Browser Console đang ghi giờ vào text. Thứ tự trong cùng một lô giữ theo số dòng.
6. **Arrival Time sống trong một bảng nhỏ của nguồn, ngoài Line Index.** Mỗi Generation giữ các đoạn `(dòng đầu, số dòng, ms)`. Khi tab thành Dormant và Line Index được dựng lại từ đĩa, `LineMetas` lấy giờ từ bảng này. Bảng mất khi tab cuối của Log Space đóng; mở lại thì các dòng có sẵn lấy giờ bắt đầu Follow mới. Thay cho: ghi giờ vào Line Index được lưu (`persist-line-index`) — nặng hơn mà không cần, vì Local Live File không có Remote Cache.
7. **ô TIMESTAMP hiện Arrival Time bằng chữ nghiêng (muted); sidebar có cờ "Arrival time".** Người dùng phân biệt được giờ app gán với giờ chương trình ghi.
8. **UTF-16: nhận BOM, báo, không giải mã.** Line Index tính theo byte UTF-8; giải mã UTF-16 cần một bản sao đã chuyển mã, ngoài phạm vi. File bắt đầu bằng `FF FE`/`FE FF` hiện "This file is UTF-16" kèm cách ghi lại bằng UTF-8. BOM UTF-8 (`EF BB BF`) ở offset 0 bị bỏ qua ở `indexing.rs` và `splitter.rs`.
9. **"Follow a browser…" gộp các bước có sẵn, không thêm loại Device.** Mục nằm trong phần máy này của bộ chọn Open. Nó dùng một Device Browser đã lưu bình thường (đầu tiên theo tên có host `127.0.0.1`/trống và cổng 9222), tạo "Browser on This Mac" khi chưa có, rồi gọi đúng các đường đã có: "Open a browser" (cùng profile riêng, nay nhận thêm URL làm tham số cuối của trình duyệt), Connect, và thêm URL Pattern. Thay cho: một Browser ẩn gắn cứng vào máy này — sẽ cần Settings, quyền agent và profile riêng của nó, trùng với Device Browser.
   - Trình duyệt đã chạy ở cổng đó: app mở URL bằng HTTP của cổng debug (`PUT /json/new?<url>`), trừ khi `/json/list` đã có tab khớp URL Pattern (làm lại không đẻ thêm tab). Không dùng CDP `Target.createTarget` vì danh sách phương thức CDP được phép của app chỉ đọc (test `allowed_methods_cannot_run_or_change_a_page`). Đây không phải chạy JavaScript; quyền agent không đổi.
   - URL Pattern mặc định là host và cổng với mọi đường dẫn (`localhost:3000/*`), vì app web khi dev đổi đường dẫn liên tục; người dùng sửa được trong hộp.
   - Ô đích chỉ liệt kê Live Log Space mà nguồn Browser Console của Device đó được thêm vào theo luật đang có hiệu lực. Hôm nay (`browser-console` "Không trộn Device") là Live Log Space đang theo cùng Device Browser; khi `multi-device-live-space` trả lời câu hỏi mở về trộn Browser Console thì danh sách tự rộng ra, ví dụ cùng Log Space với `flutter.log`.
   - Không có mục này trong MCP: agent vẫn dùng các công cụ Device Browser có sẵn, cần "Allow devices".

## Risks / Trade-offs

- [Arrival Time sai tới khoảng 250 ms vì thăm dò file, và cả lô nhận một giờ] → đủ để xen với log khác ở mức người đọc; ghi rõ trong tooltip của cờ "Arrival time". Lệch hơn nữa do chương trình tự giữ output → câu gợi ý trong hộp.
- [Đồng hồ máy này khác đồng hồ Device] → độ lệch giờ theo Device của `multi-device-live-space` xử lý khi trộn.
- [File có vài dòng có giờ lẫn trong output không có giờ (ví dụ log framework và `print`)] → nếu lô đầu có giờ, cả Generation theo luật cũ và dòng `print` thành Continuation Line. Chấp nhận cho bản này; ghi trong Open Questions.
- [Lệnh mẫu Windows chưa được thử] → task 4.3 thử trên Windows 11 Cloud PC (PowerShell 5.1 và 7) trước khi chốt chữ.
- [Bỏ BOM UTF-8 làm lệch offset byte của dòng đầu] → offset của dòng đầu bắt đầu sau BOM; test riêng.
- [Cổng 9222 đã bị chương trình khác chiếm] → hộp báo như "Open a browser" (không phải Chromium); người dùng đổi cổng trong Settings của "Browser on This Mac".
- [Người dùng đã có Device Browser riêng ở `127.0.0.1:9222`] → dùng lại nó, không tạo thêm; nguồn mang tên Device của họ.

## Migration Plan

Không có dữ liệu cần chuyển. Session cũ có Local Live File mở như trước; file không có giờ sẽ bắt đầu dùng Arrival Time từ lần mở tới.

## Open Questions

- Generation đã ở chế độ Arrival Time mà sau đó gặp dòng có giờ thì sao? Bản này giữ Arrival Time cho cả Generation.
- Tên trên Linux: "This Computer" hay tên máy (hostname)?
