## Why

Khi phát triển, log thường nằm trong output của chương trình chạy trên chính máy này (`flutter run`, `cargo run`, `npm run dev`), và output đó thường không có timestamp. Ngày 2026-12-15 người dùng quyết định app không chạy lệnh nào trên máy này (bỏ Local Command): người dùng ghi output ra file trong terminal của họ, app Follow file đó (`docs/research/devices-sources-commands-concept-model.md` §11). Hiện có ba chỗ chặn cách làm đó:

- Dòng không có timestamp của file đang Follow trở thành Continuation Line hoặc nhận `NO_TIME`, nên nằm cuối canvas và không xen được với log server hay Browser Console.
- "Browse this Mac…" luôn mở Static, không Follow được.
- PowerShell 5.1 trên Windows ghi `>` và `Tee-Object` thành UTF-16; app chỉ đọc UTF-8 nên hiện ký tự rác.

## What Changes

- **"Browse this Mac…" theo công tắc Open/Follow.** Hộp Open của hệ điều hành dùng được cho cả Follow, không chỉ Static.
- **Follow output of a program…** Một mục dưới phần máy này của bộ chọn Open. Người dùng chọn đường dẫn file log; app hiện lệnh mẫu theo hệ điều hành để copy (`… 2>&1 | tee -a <file>` cho macOS/Linux; lệnh ghi UTF-8 cho Windows), rồi Follow file đó ngay, kể cả khi file chưa có (app chờ file xuất hiện).
- **Follow a browser…** Một mục cạnh "Follow output of a program…" trong phần máy này của bộ chọn Open. Người dùng gõ URL (`localhost:3000`); app dùng Device Browser ở `127.0.0.1:9222` hoặc tự tạo "Browser on This Mac", mở Chrome/Edge với profile riêng ở URL đó (hoặc dùng lại trình duyệt đang chạy), rồi thêm URL Pattern `localhost:3000/*` vào một Live Log Space. Thay cho chuỗi New Device › Browser › Settings › Open a browser › double click › gõ URL Pattern › Follow.
- **Arrival Time** (khái niệm mới): một Local Live File đang Follow mà không có timestamp nào được nhận ra thì mỗi dòng mới lấy giờ lúc app đọc được nó. Dòng đã có trong file lúc bắt đầu Follow lấy giờ bắt đầu Follow. Text của dòng giữ nguyên. File có timestamp vẫn theo luật cũ (Continuation Line đi với dòng cha).
- **File UTF-16.** File local bắt đầu bằng BOM UTF-16 SHALL được báo rõ ("This file is UTF-16") kèm cách ghi lại bằng UTF-8, thay vì hiện ký tự rác. BOM UTF-8 ở đầu file SHALL được bỏ khỏi dòng đầu.
- **Không có dòng This Computer trong dock Devices** (quyết định 2026-12-16): Open Files đã đủ để xem log trên máy này, nên dock chỉ có các Device đã lưu.
- **Bỏ dấu vết Local Command khỏi spec và `CONTEXT.md`:** Terminal spec không còn nhắc Local Command; ADR-0027 được đánh dấu không còn áp dụng.
- Ngoài phạm vi: link "cùng máy" và Browser Device link vào This Computer (change `device-machine-link`); trộn file local với file trên Device (change `multi-device-live-space`); đọc nội dung UTF-16; Screen.

## Capabilities

### New Capabilities
- `this-computer`: máy này không có dòng trong dock Devices (mở bằng Open Files), Follow bằng hộp Open của hệ điều hành, "Follow output of a program…" với lệnh mẫu theo hệ điều hành và Follow file chưa có, "Follow a browser…" (Device Browser ở máy này, mở trình duyệt ở URL, URL Pattern trong một bước), báo file UTF-16 và bỏ BOM UTF-8.

### Modified Capabilities
- `merged-timeline`: "Dòng không có timestamp riêng" thêm Arrival Time cho Local Live File đang Follow mà không có timestamp.
- `terminal`: "Terminal chỉ có ở Live Log Space có Device" bỏ nhắc Local Command; Live Log Space trên máy này không có Terminal vì app không chạy lệnh trên máy này.

## Impact

- `crates/log_nsh/src/devices/mod.rs`: trạng thái của hộp "Follow output of a program…".
- `crates/log_nsh/src/picker_ui.rs`, `picker.rs`, `state.rs` (`browse_mac`, `pk_go`, `pk_targets`): "Browse this Mac…" theo Follow; mục "Follow output of a program…"; nhận đường dẫn file chưa có khi Follow.
- `crates/log_nsh/src/device/browser_launch.rs` (`launch_args` nhận URL), `devices/browser.rs` (`open_a_browser`, `spaces_of`), `device::store` (tạo Device Browser), `live/browser.rs` (thêm URL Pattern), `log_core/src/cdp` (mở URL trong tab mới khi trình duyệt đã chạy): "Follow a browser…".
- `crates/log_core/src/live/local.rs`, `live/source.rs`: `SourceEvent::Append` mang giờ đến; `LocalFileSource` đã chờ file chưa có (`WaitingForFile`).
- `crates/log_core/src/index/meta.rs`, `index/indexing.rs`, `parser/text.rs`, `crates/log_nsh/src/space.rs`: dùng Arrival Time khi file không có timestamp; giữ Arrival Time qua Dormant Tab.
- `crates/log_core/src/index/indexing.rs`, `live/splitter.rs`: nhận BOM UTF-16 và UTF-8.
- `CONTEXT.md`: thêm This Computer, Arrival Time; bỏ Local Command; ghi ADR-0027 không còn áp dụng. Một ADR mới cho "app không chạy lệnh trên máy này".
