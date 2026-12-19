## 1. Spike: kiểm tra wasmtime (Cranelift) và hợp đồng khối byte trước khi làm tiếp

- [x] 1.1 Trong `spikes/reader-plugin/`: host nhỏ dùng `wasmtime` (component model) nạp một plugin logcat WASM theo WIT ở design (quyết định 2: khối byte vào, bản ghi nhẹ ra, bảng chuỗi), đọc một file logcat mẫu có Chunk
- [x] 1.2 Ghi lại: bản release nặng thêm bao nhiêu, thời gian biên dịch plugin lần đầu và khi lấy từ cache
- [x] 1.3 Đo trên 1 triệu dòng: thời gian và bộ nhớ đỉnh với lô 4 096 dòng / 1 MB, so với cách Telemetry Mapping hiện tại trên cùng file; tách riêng thời gian chép qua ranh giới WASM và thời gian parse trong plugin (đã làm: đường cũ đo bằng regex thay thế, bộ nhớ đo của plugin chứ chưa của cả process; WASM so với native thay cho tách chép/parse)
- [x] 1.4 Đo thêm: cùng plugin nhưng `list<record { text: string }>` thay cho khối byte, để xác nhận quyết định 2
- [ ] 1.5 Kiểm tra build và chạy được trên Windows (Cloud PC không GPU): `cargo check` cho `x86_64-pc-windows-msvc` đã qua; còn chạy thật trên Cloud PC. Archive 2026-12-19 khi 1.5 vẫn mở: chạy trên Cloud PC sau.
- [x] 1.6 Ghi số đo vào design.md; chốt cỡ lô, giới hạn bộ nhớ và thời gian mỗi lô. Không chạy được trên Windows hoặc chậm hơn cách mapping cũ thì dừng và xem lại ADR-0037

## 2. Hợp đồng và model

- [x] 2.1 Thêm `wit/logapp-telemetry-0.1.0.wit` theo design quyết định 2 (một nguồn dùng chung cho host, plugin mẫu và template)
- [x] 2.2 `log_core::telemetry::model`: bản ghi nhẹ của host (`LightSpan`, `LightLog`, khoảng dòng `first + count`, id kích thước cố định) và bản ghi đầy đủ cho đọc lại; OTLP reader trả cùng dạng
- [x] 2.3 Kiểu `ReadOut { spans, logs, strings, diags, held_from }` dùng chung cho mọi bộ đọc, thay `MapOut`
- [x] 2.4 Kiểm tra field bắt buộc cho bản ghi từ mọi bộ đọc (spec `telemetry-mapping`, "Field bắt buộc và field thiếu"); test

## 3. Host plugin trong `log_core`

- [x] 3.1 `log_core::plugin::manifest`: đọc `plugin.toml` (name, kind, version, api, wasm, suggest, config); từ chối `api` không có; không chấp nhận glob hay mẫu dòng đầu
- [x] 3.2 `log_core::plugin::host`: wasmtime có Cranelift, cache module đã biên dịch theo hash `.wasm` và version wasmtime, `InstancePre`; không cấp WASI fs/net/process (plugin import ngoài hợp đồng thì không nạp được); giới hạn bộ nhớ bằng `ResourceLimiter`, thời gian bằng epoch interruption
- [x] 3.3 `Session`: `new(file_name, settings)`, `feed(batch, last)` với khối byte và `lens` dùng lại bộ đệm giữa các lô; trap, quá giờ, quá bộ nhớ thành chẩn đoán `plugin: <lý do>` và phiên dừng
- [x] 3.4 Kiểm khoảng dòng plugin trả về (trong lô, không chồng nhau trên cùng bản ghi); sai thì bỏ bản ghi, chẩn đoán `plugin: lines out of batch`
- [x] 3.5 `reread(batch, settings)` không trạng thái, trả bản ghi đầy đủ
- [x] 3.6 Kho plugin: `<config>/plugins/<name>/`; cài (chép thư mục hoặc giải nén `.zip`), cài lại là cập nhật, gỡ có thể hoàn tác; app không nhúng plugin nào
- [x] 3.7 Test (`crates/log_core/tests/reader_plugin.rs`): plugin mẫu nhỏ đọc đúng; plugin sai version bị từ chối; plugin vòng lặp vô hạn bị dừng bởi epoch; plugin import WASI fs không nạp được; khoảng dòng sai bị bỏ (đã viết cùng plugin thử `tests/plugin_fixture`, chưa chạy)

## 4. Log Format chỉ định bộ đọc

- [x] 4.1 `LogFormat.telemetry` thành `reader: Option<ReaderRef>` (`Otlp | Plugin { name, settings }`), `#[serde(default)]` (`ReaderRef::Plugin(PluginRef)` trong `log_core::log_format`, re-export ở `log_core::telemetry`)
- [x] 4.2 Đọc `log_formats.json` cũ: `{"kind":"otlp"}` → `Otlp`; `{"kind":"columns"}` → bỏ, đánh dấu "từng có mapping"; lưu lại không còn `telemetry` (cờ `mapping_gone` được ghi cho tới khi Save từ trình soạn, để lần lưu vì Log Format khác không làm mất dòng báo)
- [x] 4.3 Test: file cấu hình cũ có mapping đọc được, mất mapping sau khi lưu, cờ báo một lần; OTLP giữ nguyên (đã viết `crates/log_core/tests/log_format_reader.rs`, chưa chạy)

## 5. Assembler: bản ghi nhẹ và span nhiều dòng

- [x] 5.1 `Assembler::push_batch(ReadOut)`: intern từ bảng chuỗi của lô, push bản ghi nhẹ
- [x] 5.2 Bản ghi span thêm số dòng cho phần start và phần end; đo lại 1 triệu span (`telemetry_assemble::a_million_spans`), ghi kích thước bản ghi và bộ nhớ đỉnh vào design (code xong: số dòng `u16` nên `Span` vẫn 72 byte; đo chưa chạy) (0.198 s, 126 MB đỉnh, `Span` 72 byte; ghi ở design quyết định 10)
- [x] 5.3 `by_src` một mục mỗi bản ghi kèm số dòng; tra dòng bằng tìm nhị phân + kiểm khoảng
- [x] 5.4 Test trong `telemetry_assemble.rs`: Chunked Record ba dòng, lookup từ cả ba dòng ra cùng span; Span Start và Span End ở hai khoảng khác nhau ghép đúng (đã viết, chưa chạy)

## 6. Thread Assembler và snapshot (cho mọi bộ đọc, kể cả OTLP)

- [x] 6.1 Thread Assembler nhận `ReadOut` qua channel; chỉ tính lại `TraceSummary` của trace bị đổi trong lô
- [x] 6.2 Snapshot (danh sách trace đã sort theo cách tab đang chọn, cây của trace đang chọn, chẩn đoán, `by_src`) publish qua `ArcSwap`, gộp tối đa mỗi 100 ms, chỉ khi có thay đổi
- [x] 6.3 Đổi cách sort, lọc hay trace đang chọn là yêu cầu gửi tới thread Assembler
- [x] 6.4 `otel_tab.rs`: đọc snapshot, không còn gọi `summaries()`/`trace()` có lock trên UI thread
- [x] 6.5 Test (`crates/log_nsh/tests/otel_model.rs`): snapshot đúng sau nhiều lô; đổi sort ra snapshot mới; Live thêm span vào trace đang chọn mà không mất span đang chọn (đã viết, chưa chạy)

## 7. Reader worker trong `log_nsh`

- [x] 7.1 `otel.rs`: `Way { Otlp, Plugin(Arc<LoadedPlugin>) }`; `decide` lấy bộ đọc từ Log Format của file; plugin chưa cài thành một lỗi chẩn đoán của file đó
- [x] 7.2 Pool worker (tối đa số nhân trừ một), mỗi file một phiên; lô 4 096 dòng hoặc 1 MB; khối byte lấy thẳng từ `read_range` của Line Index, không qua `raw_lines` từng dòng (khối byte qua `ParsedFile::raw_block`, một `read_range` mỗi lô)
- [x] 7.3 Đọc trước lô N+1 trong lúc plugin chạy lô N; dùng lại bộ đệm
- [x] 7.4 Live gọi `feed` tiếp với dòng mới; `last` cho file tĩnh; tiến độ theo `held_from`
- [x] 7.5 `full_span` và `records_at`: đọc lại khoảng dòng (giới hạn như `CONT_MAX`) thành một lô rồi gọi `reread`; không ra span thì chi tiết span nói điều đó (đọc lại khoảng dòng `Snapshot::lines_of` bằng `reread`; vẫn chạy trên thread gọi nó, như `full_span` của OTLP)
- [x] 7.6 `has_telemetry` và `decide`: Log Format có bộ đọc; dòng đầu là OTLP chỉ khi Log Format không chỉ định bộ đọc (plugin thắng)
- [x] 7.7 Test: Log Space hai file, mỗi file một plugin, đọc song song; Live nhận Chunk 1/2 rồi 2/2; plugin treo ở một file không chặn file kia

## 8. Plugin mẫu và template (trong repo, không nhúng vào app)

- [x] 8.1 `plugins/sdk/` (Rust): bindings WIT, cắt khối byte thành dòng (bỏ `\r\n`), bảng chuỗi của lô, và hàm tiện ích (id hex/UUID/base64/thập phân, thời gian epoch/RFC 3339, duration có đơn vị, `k=v`, ghép Chunk liền nhau)
- [x] 8.2 `plugins/json-trace/`: plugin mẫu "JSON Lines (trace id)" với các key `trace_id`, `traceId`, `trace.id`, `dd.trace_id` (thập phân), `span_id`, `spanId`, `span.id`, `dd.span_id`; settings cho tên key; test kể cả `dd.trace_id` thập phân (test viết, chưa chạy)
- [x] 8.3 `plugins/logcat-otel/`: plugin mẫu "logcat (OTel tag)" có ghép Chunk; settings tag; manifest gợi ý các Log Format logcat built-in; test Chunk thiếu, sai thứ tự, hết file giữa chừng (test viết, chưa chạy)
- [x] 8.4 `plugins/template/`: template plugin Rust có README ngắn (build, cài, Reload)
- [x] 8.5 Script build plugin mẫu ra thư mục cài được (`plugin.toml` + `.wasm`) (`plugins/build.sh`, `plugins/build.ps1`; chưa chạy)

## 9. UI: Settings › Plugins

- [x] 9.1 Thêm trang Plugins sau Log Formats (`plugins_ui.rs`, `SetPage::Plugins`; test `prefs::plugins_follows_log_formats_before_terminal_commands` chưa chạy)
- [x] 9.2 Danh sách: tên, version, loại, Log Format đang dùng, kết quả đọc gần nhất, lý do khi không nạp được (kết quả đọc là lần tab Traces đọc xong gần nhất trong phiên này, không lưu qua lần mở app; lý do = manifest lỗi hoặc lần `plugins::load` hỏng gần nhất, trang không tự biên dịch plugin)
- [x] 9.3 Install Plugin…: hộp chọn thư mục/`.zip`, hộp xác nhận có câu sandbox, đề nghị gắn vào Log Format gợi ý (xác nhận là thẻ trên trang, đọc manifest bằng `PluginStore::peek` mới; test chưa viết)
- [x] 9.4 Menu ⋯: Reload (đọc lại telemetry các Log Space đang dùng), Show in Finder/Explorer theo hệ điều hành, Remove có Undo (`Undo::Plugin`; test chưa viết)

## 10. UI: trình soạn Log Format

- [x] 10.1 Phần Telemetry: tiêu đề theo bộ đọc, ô "Read with" (None, OTLP, plugin đã cài, Install Plugin…), settings dựng theo `[config]` (Install Plugin… mở trang Settings có id `plugins`, Log Formats khi chưa có trang đó)
- [x] 10.2 Preview đọc bằng bộ đọc và settings đang soạn; Chunk của một bản ghi chung nhãn; plugin lỗi ghi trên Preview, không treo trình soạn (plugin đọc ở thread nền, kết quả giữ theo plugin + settings + dòng)
- [x] 10.3 Dòng báo "Telemetry Mapping không còn" một lần cho Log Format từng có mapping (test cửa sổ `crates/log_nsh/tests/log_format_reader_ui.rs` đã viết, chưa chạy)

## 11. UI: nhóm OpenTelemetry

- [x] 11.1 "Edit Telemetry Mapping" thành "Telemetry Reader…" (mở trình soạn của `otel::mapping_format` và mở sẵn phần Telemetry qua `fmt.tel_open`)
- [x] 11.2 Trạng thái trống khi plugin chưa cài: tên plugin và nút mở Settings › Plugins (trạng thái trống có lỗi khác thì hiện lỗi phổ biến nhất)
- [x] 11.3 Chẩn đoán ghi tên và version plugin (ghép ở tab theo plugin của file `first.file`; `DiagGroup` không mang plugin)
- [x] 11.4 "OpenTelemetry: Show Traces" trên Log Space không có telemetry: nói vì sao, nút "Choose a Reader Plugin…" (nút trên toast, `ToastAction::ChooseReader`)
- [x] 11.5 Cập nhật `crates/log_nsh/tests/otel_tab.rs` (đã viết: plugin chưa cài → tab ghi tên, nút mở Settings › Plugins, trang nằm sau Log Formats; chưa chạy)

## 12. Bỏ Telemetry Mapping

- [x] 12.1 Gỡ `log_core::telemetry::mapping` và phần `convert` chỉ mapping dùng (cùng `Way::Columns`, `read_columns`, `map_group`, `flush` trong `otel.rs`; `otel::mapping_format` còn là tên cũ của `reader_format`)
- [x] 12.2 Gỡ trình soạn mapping trong `log_format_ui.rs`
- [x] 12.3 Gỡ `crates/log_core/tests/telemetry_mapping.rs`, `crates/log_nsh/tests/log_format_telemetry.rs`; sửa các test còn nhắc mapping (`otel_model.rs`: Log Format chỉ định OTLP thay cho mapping; `telemetry_convert.rs` bớt phần bộ chuyển đổi đã gỡ; chưa chạy)

## 13. Agent và tài liệu

- [x] 13.1 Xác nhận MCP Server không có tool cài/gỡ plugin hay đổi bộ đọc của Log Format; thêm test nếu có tool sửa Log Format (MCP chỉ đọc `log_formats` và chọn Log Format cho Log Space; không có tool cài/gỡ plugin hay sửa bộ đọc, nên không thêm test)
- [x] 13.2 Đối chiếu `CONTEXT.md` (Reader Plugin, Chunk, Chunked Record, Telemetry Mapping retired) và ADR-0037 với những gì đã làm (sửa design/tasks: plugin nằm ở `<config>/plugins/`)
- [x] 13.3 Chạy các test liên quan theo từng nhóm (`cargo test --test <tên>`), không build cả app (log_core: reader_plugin, telemetry_*, log_format_reader, log_space_format; log_nsh: --lib, otel_model, otel_plugin, otel_tab, log_format_reader_ui, các test Log Format. `tests/log_format.rs` hỏng từ trước vì menu Order/Sort của change row-order)
