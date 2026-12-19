## Why

Telemetry Mapping (change `otel-viewer-tab`) chỉ đọc được những dạng log mà người viết app đoán trước. Log thật của người dùng có những dạng nó không diễn đạt được: một span bị cắt thành nhiều Chunk vì chương trình ghi log giới hạn độ dài dòng, id dạng số thập phân, event của span, điều kiện nhiều vế. Mỗi dạng mới là một bản phát hành app. Người dùng muốn app chỉ lo phần nhận bản ghi và vẽ (Telemetry Model, nhóm OpenTelemetry), còn việc đọc từng format là code họ tự viết và cài vào app, như plugin của Babel (ADR-0037).

## What Changes

- **Reader Plugin mới**: một WebAssembly component người dùng cài vào app, kèm manifest `plugin.toml`. App đưa cho plugin từng lô dòng dưới dạng một khối byte nguyên như trên đĩa (kèm độ dài từng dòng); plugin trả về phần nhẹ của Span, Span Start, Span End và Log Record, mỗi bản ghi kèm khoảng dòng liền nhau đã tạo ra nó; attributes, events và body chỉ ra khi người dùng chọn bản ghi, kèm chẩn đoán (field, lý do, dòng) và các dòng nó còn giữ chờ dòng sau (Chunked Record chưa đủ). Plugin giữ trạng thái giữa các lô suốt đời Telemetry Model.
- **Hợp đồng WIT có version** `logapp:telemetry@0.1.0`. Plugin dựng theo version app không có SHALL bị từ chối khi cài, kèm lý do.
- **Sandbox**: plugin chỉ thấy các dòng app đưa; không đọc file, không mạng, không chạy lệnh; giới hạn bộ nhớ và thời gian mỗi lô. Plugin lỗi hay quá giờ thì chỉ file đó dừng đọc và được báo trong chẩn đoán.
- **Chọn plugin qua Log Format**: Log Format chỉ định Reader Plugin đọc dòng của nó (kèm settings của plugin). Plugin không tự nhận file: manifest không có glob hay mẫu dòng đầu, chỉ gợi ý Log Format nên dùng nó, hiện lúc cài.
- **Trang Plugins mới trong Settings**: cài (Install Plugin…), Reload, Remove (Undo được), xem plugin được Log Format nào dùng, báo plugin sai version.
- **Trình soạn Log Format**: phần Telemetry thành "Read with" (None, OTLP JSON Lines, các plugin đã cài, Install Plugin…), settings của plugin lấy theo `[config]` của manifest, Preview đếm bằng plugin.
- **Nhóm OpenTelemetry**: nút "Edit Telemetry Mapping" thành "Telemetry Reader…"; Log Space chưa có telemetry có nút "Choose a Reader Plugin…"; chẩn đoán ghi tên và version plugin.
- **Plugin mẫu trong repo, không nhúng vào app**: `logcat-otel` (ghép Chunk), `json-trace` (các key trace id thường gặp, kể cả `dd.trace_id` thập phân) và template Rust. Người dùng là dev, nên viết plugin là cách mở rộng duy nhất.
- **Hiệu năng**: mỗi file một worker đọc song song, đọc trước lô sau; Assembler chạy trên thread riêng và nhóm OpenTelemetry đọc snapshot của nó, nên UI không còn lock hay duyệt mọi span (có lợi cho cả OTLP).
- **Chỉ người dùng cài hay gỡ plugin**; agent không làm được (ADR-0025 không tới đây).
- **BREAKING**: **Telemetry Mapping bị bỏ.** Mapping đã lưu trong `log_formats.json` SHALL bị bỏ qua và xoá ở lần lưu sau; Log Format từng có mapping báo một lần và chỉ tới "Read with". Code `telemetry/mapping.rs` và trình soạn mapping bị gỡ.
- Không có trong change này: Transform Plugin, hợp đồng nhận byte thay vì dòng (OTLP protobuf, file nén), hiện trace chỉ có Log Record.

## Capabilities

### New Capabilities
- `reader-plugin`: Reader Plugin: hợp đồng WIT và version, manifest, sandbox và giới hạn, đọc theo lô và giữ dòng cho Live, đọc lại một bản ghi khi chọn, chọn qua Log Format, cài/gỡ (chỉ người dùng), bỏ qua mapping cũ trong `log_formats.json`.

### Modified Capabilities
- `telemetry-mapping`: bỏ các requirement của Telemetry Mapping (gắn với Log Format, phân loại dòng, gán field qua bộ chuyển đổi, thời gian từ hai trong ba field); "Field bắt buộc và field thiếu" và "Chẩn đoán mapping" áp cho bản ghi từ mọi bộ đọc. Bộ đọc OTLP và Assembler giữ nguyên.
- `otel-viewer`: nhóm có mặt theo Reader Plugin thay vì mapping; trạng thái trống có nút "Telemetry Reader…" / "Choose a Reader Plugin…"; chẩn đoán ghi plugin.
- `log-format-editor`: "Phần Telemetry" thành chọn bộ đọc và settings của plugin; "Preview của Telemetry" đếm bằng bộ đọc đã chọn.
- `settings`: thêm trang Plugins vào danh sách trang và requirement cho trang đó.

## Impact

- `crates/log_core/src/telemetry/`: bỏ `mapping.rs`; `model.rs` có bản ghi nhẹ với khoảng dòng và bản ghi đầy đủ cho đọc lại; `assemble.rs` nhận lô qua channel trên thread riêng, giữ số dòng trong bản ghi span, publish snapshot; `ReadOut` thay `MapOut`.
- `crates/log_core/src/plugin/` (mới): nạp manifest, WIT bindings, host wasmtime (cache module, `InstancePre`, giới hạn bộ nhớ, epoch interruption), phiên đọc theo khối byte.
- `crates/log_core/src/log_format.rs`: `telemetry` thành `reader: Option<ReaderRef { plugin, settings }>`; mapping cũ bị bỏ qua.
- `crates/log_nsh/src/otel.rs`: `Way` thành `Otlp | Plugin`; `read_plugin`; `full_span` đọc lại mọi dòng của span.
- `crates/log_nsh/src/log_format_ui.rs`, `otel_tab.rs`, Settings: UI mới; bỏ trình soạn mapping.
- `plugins/` (mới, trong repo): plugin mẫu và template plugin (Rust).
- Dependency mới: `wasmtime` có Cranelift (component model), luôn nhúng; `wit-bindgen` cho plugin. Phải kiểm tra chạy được trên Windows trước khi làm UI.
- Test: bỏ `telemetry_mapping.rs`, `log_format_telemetry.rs`; thêm test host plugin, plugin logcat ghép Chunk, mapping cũ bị bỏ qua.
- Tài liệu: ADR-0037; `CONTEXT.md` đã có Reader Plugin, Chunk, Chunked Record, Telemetry Mapping (retired).
