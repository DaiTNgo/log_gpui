## Why

Khi phát triển, log thường nằm trong output của chương trình chạy trên chính máy này (`flutter run`, `cargo run`, `npm run dev`), và output đó thường không có timestamp. Ngày 2026-12-15 người dùng quyết định app không chạy lệnh nào trên máy này (bỏ Local Command): người dùng ghi output ra file trong terminal của họ, app Follow file đó (`docs/research/devices-sources-commands-concept-model.md` §11). Hiện có ba chỗ chặn cách làm đó:

- Dòng không có timestamp của file đang Follow trở thành Continuation Line hoặc nhận `NO_TIME`, nên nằm cuối canvas và không xen được với log server hay Browser Console.
- Máy này không có chỗ trong dock Devices; "Browse this Mac…" luôn mở Static, không Follow được.
- PowerShell 5.1 trên Windows ghi `>` và `Tee-Object` thành UTF-16; app chỉ đọc UTF-8 nên hiện ký tự rác.

## What Changes

- **This Computer trong dock Devices.** Một dòng dựng sẵn, tên theo hệ điều hành ("This Mac", "This PC"), luôn ở đầu danh sách, không xoá, không Duplicate, không có Device Settings, không có tab Device, không có Device Shell, không có Terminal. Bấm (một lần hoặc double click) mở bộ chọn Open ở phần máy này với Follow bật.
- **"Browse this Mac…" theo công tắc Open/Follow.** Hộp Open của hệ điều hành dùng được cho cả Follow, không chỉ Static.
- **Follow output of a program…** Một mục dưới phần máy này của bộ chọn và trong menu chuột phải của This Computer. Người dùng chọn đường dẫn file log; app hiện lệnh mẫu theo hệ điều hành để copy (`… 2>&1 | tee -a <file>` cho macOS/Linux; lệnh ghi UTF-8 cho Windows), rồi Follow file đó ngay, kể cả khi file chưa có (app chờ file xuất hiện).
- **Arrival Time** (khái niệm mới): một Local Live File đang Follow mà không có timestamp nào được nhận ra thì mỗi dòng mới lấy giờ lúc app đọc được nó. Dòng đã có trong file lúc bắt đầu Follow lấy giờ bắt đầu Follow. Text của dòng giữ nguyên. File có timestamp vẫn theo luật cũ (Continuation Line đi với dòng cha).
- **File UTF-16.** File local bắt đầu bằng BOM UTF-16 SHALL được báo rõ ("This file is UTF-16") kèm cách ghi lại bằng UTF-8, thay vì hiện ký tự rác. BOM UTF-8 ở đầu file SHALL được bỏ khỏi dòng đầu.
- **Bỏ dấu vết Local Command khỏi spec và `CONTEXT.md`:** Terminal spec không còn nhắc Local Command; ADR-0027 được đánh dấu không còn áp dụng.
- Ngoài phạm vi: link "cùng máy" và Browser Device link vào This Computer (change `device-machine-link`); trộn file local với file trên Device (change `multi-device-live-space`); đọc nội dung UTF-16; Screen.

## Capabilities

### New Capabilities
- `this-computer`: dòng This Computer trong dock Devices, cách bấm và menu của nó, Follow bằng hộp Open của hệ điều hành, "Follow output of a program…" với lệnh mẫu theo hệ điều hành và Follow file chưa có, báo file UTF-16 và bỏ BOM UTF-8.

### Modified Capabilities
- `merged-timeline`: "Dòng không có timestamp riêng" thêm Arrival Time cho Local Live File đang Follow mà không có timestamp.
- `device-connection`: "Danh sách Devices phẳng" có thêm dòng This Computer ở đầu; "Dock Devices khi chưa có Device" vẫn có dòng This Computer; "Menu chuột phải của dòng Device" có menu riêng cho This Computer.
- `terminal`: "Terminal chỉ có ở Live Log Space có Device" bỏ nhắc Local Command; Live Log Space trên máy này không có Terminal vì app không chạy lệnh trên máy này.

## Impact

- `crates/log_nsh/src/devices/dock.rs`, `devices/mod.rs`: dòng This Computer, bấm mở bộ chọn, menu chuột phải riêng; `os_words.rs` cho tên.
- `crates/log_nsh/src/picker_ui.rs`, `picker.rs`, `state.rs` (`browse_mac`, `pk_go`, `pk_targets`): "Browse this Mac…" theo Follow; mục "Follow output of a program…"; nhận đường dẫn file chưa có khi Follow.
- `crates/log_core/src/live/local.rs`, `live/source.rs`: `SourceEvent::Append` mang giờ đến; `LocalFileSource` đã chờ file chưa có (`WaitingForFile`).
- `crates/log_core/src/index/meta.rs`, `index/indexing.rs`, `parser/text.rs`, `crates/log_nsh/src/space.rs`: dùng Arrival Time khi file không có timestamp; giữ Arrival Time qua Dormant Tab.
- `crates/log_core/src/index/indexing.rs`, `live/splitter.rs`: nhận BOM UTF-16 và UTF-8.
- `CONTEXT.md`: thêm This Computer, Arrival Time; bỏ Local Command; ghi ADR-0027 không còn áp dụng. Một ADR mới cho "app không chạy lệnh trên máy này".
