## Context

Change `otel-viewer-tab` (ADR-0035) dựng bốn lớp: Log Format tách cột → Telemetry Mapping đổi một dòng thành bản ghi → Assembler ghép nhiều dòng → Telemetry Model mà nhóm OpenTelemetry đọc. Lớp thứ hai là dữ liệu khai báo với danh sách bộ chuyển đổi đóng, và không đọc được log có Chunk (một record bị cắt thành nhiều Parent Line vì giới hạn độ dài dòng), id thập phân, event của span. ADR-0037 thay lớp thứ hai bằng Reader Plugin: WebAssembly người dùng cài, chọn qua Log Format. Ba lớp còn lại giữ nguyên.

Hiện trạng code liên quan:
- `log_core::telemetry::{mapping, convert, otlp, assemble, model, diag}`; `MapOut { records, hits }` là chỗ nối giữa bộ đọc và Assembler.
- `log_nsh::otel`: một thread `otel-model` cho mỗi lineage của Log Space; `Way { Otlp, Columns }`; đọc theo lô 4096 dòng (OTLP 1024); Live đọc tiếp từ `done`; `full_span` đọc lại `src` và `end_src`.
- `LogFormat.telemetry: Option<TelemetrySpec>` trong `log_formats.json`.
- Người dùng chạy trên Windows 11 Cloud PC không GPU: mọi dependency phải build và chạy ở đó.

## Goals / Non-Goals

**Goals:**
- Một hợp đồng duy nhất để đọc mọi format log tự viết thành bản ghi OTel, do người dùng viết và cài.
- Plugin không làm hỏng được app hay máy: sandbox, giới hạn, lỗi chỉ dừng file đó.
- Giữ liên kết hai chiều span ↔ dòng gốc trong Main View, kể cả với Chunked Record.
- Chọn plugin một lần cho mỗi Log Format.
- Người dùng là dev: viết plugin là cách mở rộng duy nhất, không có đường cấu hình không cần code.
- Live Log Space chạy như bây giờ.

**Non-Goals:**
- Transform Plugin (bản ghi vào, bản ghi ra, xếp chuỗi).
- Hợp đồng nhận byte (OTLP protobuf, file nén, tài liệu JSON nguyên file như Jaeger/Zipkin export).
- Hiện trace chỉ có Log Record (change riêng).
- Kho plugin trực tuyến, tự cập nhật plugin, ký số plugin.
- Agent cài hay gỡ plugin.

## Decisions

### 1. WebAssembly component, host là wasmtime với Cranelift (JIT)

Plugin là một WASM component theo component model. Host là `wasmtime` có Cranelift, biên dịch plugin ra mã máy: runtime nhanh nhất trong các lựa chọn, và tốc độ là tiêu chí chọn (người dùng quyết định 2026-12-19). Dung lượng bản build tăng thêm được chấp nhận và luôn nhúng sẵn trong app: không có bản tải riêng, không có bản build không telemetry. Code không chạy không tốn RAM hay CPU (hệ điều hành chỉ nạp trang code được dùng), và Telemetry Model chỉ khởi động khi cần.
- Thay vì `wasmi` hay wasmtime chỉ có interpreter Pulley: nhỏ hơn nhưng chậm hơn nhiều lần.
- Thay vì tải runtime khi cần (thư viện động): Rust không có ABI ổn định, thư viện phải khớp đúng version app, phải ký và notarize theo từng nền tảng.
- Thay vì JS nhúng (QuickJS): chậm hơn trên hàng triệu dòng, sandbox phải tự dựng, API không có version. JS vẫn viết plugin được qua componentize-js.
- Thay vì Lua/Rhai: ngôn ngữ riêng, sandbox tự dựng.
- Thay vì thư viện động làm plugin: không có sandbox, phải build theo từng nền tảng.
- Module đã biên dịch được cache theo hash của file `.wasm` và version wasmtime, để mở lại Log Space không phải biên dịch lại.

### 2. Hợp đồng `logapp:telemetry@0.1.0`

```wit
package logapp:telemetry@0.1.0;

interface types {
    record src  { file: u32, line: u64 }
    record line { src: src, text: string }
    variant attr-value { str(string), int(s64), float(f64), boolean(bool) }
    type attrs = list<tuple<string, attr-value>>;
    enum span-kind   { unspecified, internal, server, client, producer, consumer }
    enum status-code { unset, ok, error }
    record event { time-ns: u64, name: string, attrs: attrs }
    record span-rec {
        srcs: list<src>,
        trace-id: list<u8>, span-id: list<u8>, parent: option<list<u8>>,
        name: string, service: string, kind: span-kind,
        status: status-code, status-message: string,
        start-ns: option<u64>, end-ns: option<u64>,
        attrs: attrs, resource: attrs, events: list<event>,
    }
    record log-rec {
        srcs: list<src>, time-ns: u64, severity: u8, body: string,
        trace-id: option<list<u8>>, span-id: option<list<u8>>,
        service: string, attrs: attrs,
    }
    variant record { span(span-rec), span-start(span-rec), span-end(span-rec), log(log-rec) }
    enum level { error, warning }
    record diag { field: string, reason: string, level: level, src: src }
    record batch-out { records: list<record>, diags: list<diag>, held-from: option<src> }
}

interface reader {
    use types.{line, batch-out};
    resource session {
        constructor(file-name: string, settings: string);
        feed: func(lines: list<line>, last: bool) -> batch-out;
    }
    reread: func(lines: list<line>, settings: string) -> batch-out;
}

world reader-plugin { export reader; }
```

- `srcs` liệt kê mọi dòng tạo nên bản ghi; dòng đầu là dòng của bản ghi (để nhảy tới). Chunked Record có `srcs` là các Chunk theo thứ tự.
- `held-from`: dòng đầu tiên plugin còn giữ chưa thành bản ghi. Host dùng nó cho tiến độ; với file tĩnh, `feed(…, last = true)` buộc plugin xả hoặc báo lỗi phần còn giữ.
- `reread` không có trạng thái: cùng các dòng SHALL cho cùng bản ghi. Host dùng nó khi người dùng chọn span.
- `settings` là chuỗi JSON theo `[config]` của manifest.
- Bản ghi đi qua `MapOut` như bây giờ: Assembler không biết bản ghi tới từ plugin.

### 3. Manifest và chỗ lưu

```toml
name    = "logcat-otel"
kind    = "reader"
version = "0.1.0"
api     = "logapp:telemetry@0.1.0"
wasm    = "logcat_otel.wasm"
suggest = ["builtin-logcat", "builtin-logcat-time"]   # Log Format gợi ý, hiện lúc cài
[config]
tag = { type = "string", default = "OTel", label = "Log tag" }
```

- Cài = chép thư mục hoặc `.zip` (có `plugin.toml` và `.wasm`) vào `<app data>/plugins/<name>/`. Cài lại cùng tên là cập nhật.
- Không có `globs`, không có mẫu dòng đầu (ADR-0037).
- `api` khác version app có thì bị từ chối khi cài, kèm lý do.
- App không nhúng plugin nào. Plugin mẫu (`plugins/logcat-otel`, `plugins/json-trace`) và template nằm trong repo để dev build và cài như mọi plugin khác.

### 4. Chọn qua Log Format

`LogFormat.telemetry: Option<TelemetrySpec>` thành `LogFormat.reader: Option<ReaderRef>`, với `ReaderRef = Otlp | Plugin { name, settings }`. Việc file nào đọc bằng Log Format nào giữ nguyên (ADR-0022, ADR-0029). Phát hiện OTLP theo dòng đầu tiên giữ nguyên như hiện tại, vì OTLP là bộ đọc dựng sẵn.

Log Format chỉ định plugin chưa cài (hoặc đã gỡ): file không có telemetry, nhóm OpenTelemetry báo "Plugin `x` chưa cài" kèm nút mở trang Plugins.

### 5. Host đọc theo lô

`log_nsh::otel`:
- `Way { Otlp, Plugin(Arc<LoadedPlugin>) }`.
- `read_plugin`: lấy dòng thô (`raw_lines`, không tách cột lại; khác cách mapping phải `parse_uncached`) theo lô `BATCH`, gọi `feed` một lần mỗi lô, `deliver` vào Assembler. Không tách cột lại là bớt được lượt tốn CPU nhất của cách cũ.
- Mỗi file một `session` sống cùng Telemetry Model; Live gọi `feed` tiếp với dòng mới, `last = false`.
- `Store` mỗi phiên có giới hạn bộ nhớ (mặc định 64 MB) và fuel theo lô. Trap, hết fuel hay hết bộ nhớ: phiên đó dừng, file đó ghi chẩn đoán `plugin: <lý do>` ở dòng đầu của lô, các file khác đọc tiếp.
- Không cấp WASI filesystem, network hay process: plugin import gì ngoài hợp đồng thì không nạp được.

### 6. Dòng của span nhiều hơn hai dòng

Assembler giữ `src` và `end_src` trong bản ghi 72 byte như hiện tại. Span có hơn hai dòng (Chunk) giữ toàn bộ `srcs` trong bảng phụ `HashMap<u32 /* store no */, Box<[Src]>>`. `full_span` lấy mọi dòng đó, đọc lại qua Row Cache (giới hạn như `CONT_MAX`) rồi gọi `reread`. Span một hay hai dòng không tốn thêm byte nào. `by_src` ghi mọi dòng của bản ghi để chọn Chunk nào trong Main View cũng ra đúng span.

### 7. Bỏ Telemetry Mapping

- `log_core::telemetry::mapping` và trình soạn mapping bị gỡ. `convert` giữ những hàm OTLP reader dùng.
- `log_formats.json`: trường `telemetry` kiểu `columns` bị bỏ qua khi đọc (giống Extraction Rules, rule 36) và mất ở lần lưu sau. Log Format có mapping cũ ghi một dấu "đã có Telemetry Mapping" để trình soạn báo một lần.
- `telemetry: {"kind":"otlp"}` đọc thành `reader: Otlp`.

### 8. UI

- Settings › Plugins: danh sách (tên, version, loại, Log Format đang dùng, kết quả đọc gần nhất), Install Plugin…, menu ⋯ (Reload, Show in Finder/Explorer, Remove có Undo). Lúc cài hiện hộp xác nhận ghi tên, version và câu sandbox, rồi đề nghị gắn vào các Log Format trong `suggest`.
- Trình soạn Log Format: phần Telemetry có "Read with" và settings dựng theo `[config]`; Preview chạy `reread` trên các dòng đang preview.
- Nhóm OpenTelemetry: "Telemetry Reader…" mở đúng phần Telemetry của Log Format đang đọc; chẩn đoán ghi `<plugin> <version> · <field>: <lý do>`.
- Agent: MCP Server không có tool nào cài, gỡ hay đổi Reader của Log Format.

## Risks / Trade-offs

- [wasmtime không build hay không chạy được trên Windows Cloud PC] → Nhóm task 1 là spike kiểm tra trước; dung lượng tăng thêm thì chấp nhận, chỉ ghi lại số đo.
- [Biên dịch plugin bằng Cranelift lần đầu mất thời gian] → Cache module đã biên dịch; spike đo thời gian biên dịch lần đầu.
- [Gọi qua ranh giới WASM tốn CPU] → Một lần mỗi lô 4096 dòng; spike đo trên 1 triệu dòng logcat, mục tiêu không chậm hơn cách mapping cũ.
- [Plugin không xác định (cùng dòng cho bản ghi khác) làm chi tiết span lệch với danh sách] → Ghi rõ trong hợp đồng; chi tiết span không khớp span id thì báo "plugin đọc lại không ra span này".
- [Mapping của người dùng mất khi nâng cấp] → Tính năng mới có trong main từ 17/12; báo một lần trên Log Format, chỉ tới "Read with".
- [Plugin chạy lâu làm model chậm] → fuel mỗi lô; hết fuel là lỗi của file đó, không treo thread.

## Migration Plan

- Đọc `log_formats.json` cũ: `otlp` → `reader: Otlp`; `columns` → bỏ, đánh dấu để báo. Lưu lại thì không còn `telemetry`.
- Thư mục `<app data>/plugins/` tạo khi cài plugin đầu tiên.
- Rollback: bản cũ đọc `log_formats.json` mới thì bỏ qua trường `reader` lạ, Log Format không có telemetry.

## Open Questions

- Giới hạn mặc định (64 MB, fuel mỗi lô) đặt sau khi spike đo.
- Template plugin JS (componentize-js) có làm trong change này không, hay chỉ Rust.
