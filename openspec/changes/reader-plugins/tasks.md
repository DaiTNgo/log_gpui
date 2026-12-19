## 1. Spike: kiểm tra wasmtime (Cranelift) trước khi làm tiếp

- [ ] 1.1 Trong `spikes/reader-plugin/`: host nhỏ dùng `wasmtime` (component model) nạp một plugin logcat WASM theo WIT ở design (quyết định 2), đọc một file logcat mẫu có Chunk
- [ ] 1.2 Ghi lại: bản release nặng thêm bao nhiêu, thời gian biên dịch plugin lần đầu và khi lấy từ cache
- [ ] 1.3 Đo: CPU và bộ nhớ đỉnh khi đọc 1 triệu dòng theo lô 4096, so với cách Telemetry Mapping hiện tại trên cùng file
- [ ] 1.4 Kiểm tra build và chạy được trên Windows (Cloud PC không GPU)
- [ ] 1.5 Ghi số đo vào design.md; chốt giới hạn bộ nhớ và fuel mặc định. Không chạy được trên Windows hoặc chậm hơn cách mapping cũ thì dừng và xem lại ADR-0037

## 2. Hợp đồng và model

- [ ] 2.1 Thêm `wit/logapp-telemetry-0.1.0.wit` (một nguồn dùng chung cho host, plugin mẫu và template)
- [ ] 2.2 `log_core::telemetry::model`: `SpanRec` và `LogRec` có `srcs: Vec<Src>` (dòng đầu là dòng của bản ghi); giữ `src()` trả dòng đầu
- [ ] 2.3 Chuyển `MapOut` từ `mapping.rs` sang module dùng chung (`telemetry::read`)
- [ ] 2.4 Kiểm tra field bắt buộc cho bản ghi từ mọi bộ đọc (spec `telemetry-mapping`, "Field bắt buộc và field thiếu"); test

## 3. Host plugin trong `log_core`

- [ ] 3.1 `log_core::plugin::manifest`: đọc `plugin.toml` (name, kind, version, api, wasm, suggest, config); từ chối `api` không có; không chấp nhận glob hay mẫu dòng đầu
- [ ] 3.2 `log_core::plugin::host`: wasmtime có Cranelift, cache module đã biên dịch theo hash `.wasm` và version wasmtime; nạp component, không cấp WASI fs/net/process (plugin import ngoài hợp đồng thì không nạp được); `Store` có giới hạn bộ nhớ và fuel mỗi lô
- [ ] 3.3 `Session`: `new(file_name, settings)`, `feed(lines, last) -> MapOut + held_from`; trap/hết fuel/hết bộ nhớ thành một chẩn đoán `plugin: <lý do>` và phiên dừng
- [ ] 3.4 `reread(lines, settings)` không trạng thái
- [ ] 3.5 Kho plugin: `<app data>/plugins/<name>/`; cài (chép thư mục hoặc giải nén `.zip`), cài lại là cập nhật, gỡ có thể hoàn tác; app không nhúng plugin nào
- [ ] 3.6 Test (`crates/log_core/tests/reader_plugin.rs`): plugin mẫu nhỏ đọc đúng; plugin sai version bị từ chối; plugin vòng lặp vô hạn bị dừng bởi fuel; plugin import WASI fs không nạp được

## 4. Log Format chỉ định bộ đọc

- [ ] 4.1 `LogFormat.telemetry` thành `reader: Option<ReaderRef>` (`Otlp | Plugin { name, settings }`), `#[serde(default)]`
- [ ] 4.2 Đọc `log_formats.json` cũ: `{"kind":"otlp"}` → `Otlp`; `{"kind":"columns"}` → bỏ, đánh dấu "từng có mapping"; lưu lại không còn `telemetry`
- [ ] 4.3 Test: file cấu hình cũ có mapping đọc được, mất mapping sau khi lưu, cờ báo một lần; OTLP giữ nguyên

## 5. Assembler: span nhiều dòng

- [ ] 5.1 Bảng phụ `srcs` cho span có hơn hai dòng; span một hay hai dòng không tốn thêm
- [ ] 5.2 `by_src` ghi mọi dòng của bản ghi: chọn Chunk nào cũng ra span đó
- [ ] 5.3 `Assembler::srcs_of(span)`; test trong `telemetry_assemble.rs` (Chunked Record ba dòng: lookup từ cả ba dòng)

## 6. Telemetry Model trong `log_nsh`

- [ ] 6.1 `otel.rs`: `Way { Otlp, Plugin(Arc<LoadedPlugin>) }`; `decide` lấy bộ đọc từ Log Format của file; plugin chưa cài thành một lỗi chẩn đoán của file đó
- [ ] 6.2 `read_plugin`: dòng thô theo lô `BATCH`, một phiên mỗi file sống cùng model, Live gọi `feed` tiếp, `last` cho file tĩnh, tiến độ theo `held_from`
- [ ] 6.3 `full_span` và `records_at` đọc lại mọi dòng của bản ghi (giới hạn như `CONT_MAX`) rồi gọi `reread`; không ra span thì chi tiết span nói điều đó
- [ ] 6.4 `has_telemetry`: Log Format có bộ đọc, hoặc dòng đầu là OTLP
- [ ] 6.5 Test (`crates/log_nsh/tests/otel_model.rs`): Log Space hai file, mỗi file một plugin; Live nhận Chunk 1/2 rồi 2/2; plugin treo ở một file không chặn file kia

## 7. Plugin mẫu và template (trong repo, không nhúng vào app)

- [ ] 7.1 `plugins/sdk/` (Rust): bindings WIT và hàm tiện ích (id hex/UUID/base64/thập phân, thời gian epoch/RFC 3339, duration có đơn vị, `k=v`, ghép Chunk liền nhau)
- [ ] 7.2 `plugins/json-trace/`: plugin mẫu "JSON Lines (trace id)" với các key `trace_id`, `traceId`, `trace.id`, `dd.trace_id` (thập phân), `span_id`, `spanId`, `span.id`, `dd.span_id`; settings cho tên key; test kể cả `dd.trace_id` thập phân
- [ ] 7.3 `plugins/logcat-otel/`: plugin mẫu "logcat (OTel tag)" có ghép Chunk; settings tag; manifest gợi ý các Log Format logcat built-in; test Chunk thiếu, sai thứ tự, hết file giữa chừng
- [ ] 7.4 `plugins/template/`: template plugin Rust có README ngắn (build, cài, Reload)
- [ ] 7.5 Script build plugin mẫu ra thư mục cài được (`plugin.toml` + `.wasm`)

## 8. UI: Settings › Plugins

- [ ] 8.1 Thêm trang Plugins sau Log Formats
- [ ] 8.2 Danh sách: tên, version, loại, Log Format đang dùng, kết quả đọc gần nhất, lý do khi không nạp được
- [ ] 8.3 Install Plugin…: hộp chọn thư mục/`.zip`, hộp xác nhận có câu sandbox, đề nghị gắn vào Log Format gợi ý
- [ ] 8.4 Menu ⋯: Reload (đọc lại telemetry các Log Space đang dùng), Show in Finder/Explorer theo hệ điều hành, Remove có Undo

## 9. UI: trình soạn Log Format

- [ ] 9.1 Phần Telemetry: tiêu đề theo bộ đọc, ô "Read with" (None, OTLP, plugin đã cài, Install Plugin…), settings dựng theo `[config]`
- [ ] 9.2 Preview đọc bằng bộ đọc và settings đang soạn; Chunk của một bản ghi chung nhãn; plugin lỗi ghi trên Preview, không treo trình soạn
- [ ] 9.3 Dòng báo "Telemetry Mapping không còn" một lần cho Log Format từng có mapping

## 10. UI: nhóm OpenTelemetry

- [ ] 10.1 "Edit Telemetry Mapping" thành "Telemetry Reader…"
- [ ] 10.2 Trạng thái trống khi plugin chưa cài: tên plugin và nút mở Settings › Plugins
- [ ] 10.3 Chẩn đoán ghi tên và version plugin
- [ ] 10.4 "OpenTelemetry: Show Traces" trên Log Space không có telemetry: nói vì sao, nút "Choose a Reader Plugin…"
- [ ] 10.5 Cập nhật `crates/log_nsh/tests/otel_tab.rs`

## 11. Bỏ Telemetry Mapping

- [ ] 11.1 Gỡ `log_core::telemetry::mapping` và phần `convert` chỉ mapping dùng
- [ ] 11.2 Gỡ trình soạn mapping trong `log_format_ui.rs`
- [ ] 11.3 Gỡ `crates/log_core/tests/telemetry_mapping.rs`, `crates/log_nsh/tests/log_format_telemetry.rs`; sửa các test còn nhắc mapping

## 12. Agent và tài liệu

- [ ] 12.1 Xác nhận MCP Server không có tool cài/gỡ plugin hay đổi bộ đọc của Log Format; thêm test nếu có tool sửa Log Format
- [ ] 12.2 Đối chiếu `CONTEXT.md` (Reader Plugin, Chunk, Chunked Record, Telemetry Mapping retired) và ADR-0037 với những gì đã làm
- [ ] 12.3 Chạy các test liên quan theo từng nhóm (`cargo test --test <tên>`), không build cả app
