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

### 2. Hợp đồng `logapp:telemetry@0.1.0`: một khối byte vào, bản ghi nhẹ ra

Hiệu năng của cả tính năng nằm ở hợp đồng này, nên nó được thiết kế để mỗi lô chỉ chép dữ liệu một lần mỗi chiều và không cấp phát theo từng dòng.

```wit
package logapp:telemetry@0.1.0;

interface types {
    /// Các dòng liền nhau của một bản ghi: dòng đầu (số dòng trong file) và số dòng.
    record lines { first: u64, count: u32 }
    type trace-id = tuple<u64, u64>;
    type span-id  = u64;
    enum span-kind   { unspecified, internal, server, client, producer, consumer }
    enum status-code { unset, ok, error }
    enum span-part   { whole, start, end }

    /// Phần nhẹ: đúng những gì Telemetry Model giữ. `name`, `service` là chỉ số vào `strings` của lô.
    record light-span {
        lines: lines, part: span-part,
        trace-id: trace-id, span-id: span-id, parent: option<span-id>,
        name: u32, service: u32, kind: span-kind, status: status-code,
        start-ns: option<u64>, end-ns: option<u64>,
    }
    record light-log {
        lines: lines, time-ns: u64, severity: u8,
        trace-id: option<trace-id>, span-id: option<span-id>, service: u32,
    }
    enum level { error, warning }
    /// `field`, `reason` cũng là chỉ số vào `strings`: 120 000 lỗi giống nhau không chép 120 000 chuỗi.
    record diag { field: u32, reason: u32, level: level, line: u64 }
    record batch-out {
        spans: list<light-span>, logs: list<light-log>,
        strings: list<string>, diags: list<diag>,
        held-from: option<u64>,
    }

    /// Phần đầy đủ: chỉ khi đọc lại một bản ghi.
    variant attr-value { str(string), int(s64), float(f64), boolean(bool) }
    type attrs = list<tuple<string, attr-value>>;
    record event { time-ns: u64, name: string, attrs: attrs }
    record full-span { light: light-span, status-message: string, attrs: attrs, resource: attrs, events: list<event> }
    record full-log  { light: light-log, body: string, attrs: attrs }
    record full-out  { spans: list<full-span>, logs: list<full-log>, strings: list<string>, diags: list<diag> }

    /// Một lô: các dòng liền nhau `first-line ..` của file, nguyên byte như trên đĩa.
    /// `lens[i]` là độ dài dòng i kể cả ký tự xuống dòng; SDK cắt dòng và bỏ `\r\n`.
    record batch { first-line: u64, bytes: list<u8>, lens: list<u32> }
}

interface reader {
    use types.{batch, batch-out, full-out};
    resource session {
        constructor(file-name: string, settings: string);
        feed: func(batch: batch, last: bool) -> batch-out;
    }
    reread: func(batch: batch, settings: string) -> full-out;
}

world reader-plugin { export reader; }
```

- **Một khối byte, không `list<string>`.** `raw_lines` đã đọc cả lô bằng một lần `read_range` liền mạch (`index/file.rs`); khối đó đi thẳng vào bộ nhớ WASM. `list<record { text: string }>` sẽ bắt component model cấp phát và chép 4 096 chuỗi mỗi lô. Host không tạo `String` và không kiểm tra UTF-8 cho từng dòng.
- **Lượt quét chỉ trả phần nhẹ** (`feed`): id cố định kích thước (không `list<u8>`), tên và service qua bảng chuỗi của lô (4 096 span "GET /orders" gửi một chuỗi). Attributes, events, resource, body chỉ qua `reread`, đúng với việc model chỉ giữ phần nhẹ.
- **`lines` là một khoảng**, vì Chunk của một bản ghi luôn liền nhau; dòng đầu là dòng của bản ghi (để nhảy tới). Span Start và Span End là hai bản ghi, mỗi bản ghi một khoảng.
- `held-from`: dòng đầu tiên plugin còn giữ. Host dùng cho tiến độ; với file tĩnh, `feed(…, last = true)` buộc plugin xả hoặc báo lỗi phần còn giữ.
- `reread` không có trạng thái: cùng các dòng SHALL cho cùng bản ghi.
- `settings` là chuỗi JSON theo `[config]` của manifest.
- SDK (`plugins/sdk`) che phần cắt dòng, bảng chuỗi và đổi id, để plugin viết như đọc từng dòng.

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

- Cài = chép thư mục hoặc `.zip` (có `plugin.toml` và `.wasm`) vào `<config>/plugins/<name>/` (thư mục config của app, `LOG_NSH_CONFIG_DIR` nếu có); module đã biên dịch cache ở `<cache>/plugin-modules/`. Cài lại cùng tên là cập nhật.
- Không có `globs`, không có mẫu dòng đầu (ADR-0037).
- `api` khác version app có thì bị từ chối khi cài, kèm lý do.
- App không nhúng plugin nào. Plugin mẫu (`plugins/logcat-otel`, `plugins/json-trace`) và template nằm trong repo để dev build và cài như mọi plugin khác.

### 4. Chọn qua Log Format

`LogFormat.telemetry: Option<TelemetrySpec>` thành `LogFormat.reader: Option<ReaderRef>`, với `ReaderRef = Otlp | Plugin { name, settings }`. Việc file nào đọc bằng Log Format nào giữ nguyên (ADR-0022, ADR-0029). Phát hiện OTLP theo dòng đầu tiên chỉ áp khi Log Format của file không chỉ định bộ đọc nào; khi nó chỉ định một Reader Plugin, plugin thắng (người dùng chốt 2026-12-19), để chỉ có một câu trả lời cho "file này đọc bằng gì".

Log Format chỉ định plugin chưa cài (hoặc đã gỡ): file không có telemetry, nhóm OpenTelemetry báo "Plugin `x` chưa cài" kèm nút mở trang Plugins.

### 5. Host đọc theo lô: mỗi file một worker, đọc trước lô sau

```
Line Index ─spans()─▶ read_range (1 khối) ─▶ Reader worker (1 / file, pool) ─feed─▶ plugin
                                                        │  (đọc trước lô N+1 trong lúc plugin chạy lô N)
                                                        └─ batch-out ─channel─▶ Assembler thread (quyết định 9)
```

- `Way { Otlp, Plugin(Arc<LoadedPlugin>) }`. OTLP cũng chạy trên worker và trả cùng dạng bản ghi nhẹ.
- **Lô** khoảng 4 096 dòng hoặc 1 MB, cái nào tới trước (dòng OTLP dài).
- **Pool worker**: mỗi file một phiên (`Store` của wasmtime chuyển được giữa thread), pool tối đa số nhân trừ một. Log Space nhiều file đọc song song; hiện tại các file đọc nối tiếp trên một thread. Một file không chia nhỏ được vì plugin giữ trạng thái Chunk.
- **Đọc trước** lô N+1 (double buffer) trong lúc plugin chạy lô N; bộ đệm host và bộ nhớ WASM dùng lại giữa các lô.
- Live: phiên sống cùng Telemetry Model, `feed` tiếp với dòng mới, `last = false`.
- **wasmtime**: `InstancePre` để mở phiên không phải resolve import lại; module đã biên dịch được cache (quyết định 1); giới hạn thời gian bằng **epoch interruption** (chỉ kiểm một cờ, thay cho fuel vốn chèn bộ đếm vào mọi vòng lặp); giới hạn bộ nhớ bằng `ResourceLimiter` (mặc định 64 MB). Trap, quá giờ hay quá bộ nhớ: phiên đó dừng, file đó ghi chẩn đoán `plugin: <lý do>` ở dòng đầu của lô, các file khác đọc tiếp.
- Không cấp WASI filesystem, network hay process: plugin import gì ngoài hợp đồng thì không nạp được.
- Mỗi lần gọi là một lô: 1 triệu dòng khoảng 250 lần qua ranh giới WASM.

### 6. Span nhiều dòng: khoảng dòng trong bản ghi, không bảng phụ

Bản ghi span của Assembler thêm số dòng cho phần start và phần end (bên cạnh `src_line`, `end_line`), có thể làm nó tăng từ 72 lên 80 byte; spike đo lại với 1 triệu span. `by_src` ghi một mục cho mỗi bản ghi với số dòng của nó; tra một dòng là tìm nhị phân mục có dòng đầu lớn nhất không vượt dòng đó rồi kiểm dòng nằm trong khoảng, nên chọn Chunk nào trong Main View cũng ra đúng span. `full_span` đọc lại khoảng dòng (giới hạn như `CONT_MAX`) thành một lô rồi gọi `reread`.

### 7. Bỏ Telemetry Mapping

- `log_core::telemetry::mapping` và trình soạn mapping bị gỡ. `convert` giữ những hàm OTLP reader dùng.
- `log_formats.json`: trường `telemetry` kiểu `columns` bị bỏ qua khi đọc (giống Extraction Rules, rule 36) và mất ở lần lưu sau. Log Format có mapping cũ ghi một dấu "đã có Telemetry Mapping" để trình soạn báo một lần.
- `telemetry: {"kind":"otlp"}` đọc thành `reader: Otlp`.

### 8. UI

- Settings › Plugins: danh sách (tên, version, loại, Log Format đang dùng, kết quả đọc gần nhất), Install Plugin…, menu ⋯ (Reload, Show in Finder/Explorer, Remove có Undo). Lúc cài hiện hộp xác nhận ghi tên, version và câu sandbox, rồi đề nghị gắn vào các Log Format trong `suggest`.
- Trình soạn Log Format: phần Telemetry có "Read with" và settings dựng theo `[config]`; Preview chạy `reread` trên các dòng đang preview.
- Nhóm OpenTelemetry: "Telemetry Reader…" mở đúng phần Telemetry của Log Format đang đọc; chẩn đoán ghi `<plugin> <version> · <field>: <lý do>`.
- Agent: MCP Server không có tool nào cài, gỡ hay đổi Reader của Log Format.

### 9. Assembler trên thread riêng, UI đọc snapshot

Hiện tại `deliver` lock Assembler mỗi lô, và cứ 250 ms khi version đổi UI thread gọi `summaries()`: lock, duyệt **mọi span**, sort. Đó là nguồn giật lớn nhất khi dựng và khi Live, và không phụ thuộc bộ đọc.

- Worker gửi `batch-out` qua channel tới **một thread Assembler**. Thread này intern chuỗi từ bảng của lô, push bản ghi, và chỉ tính lại `TraceSummary` của các trace bị đổi trong lô.
- Sau mỗi lô (gộp tối đa mỗi 100 ms), thread publish một **snapshot**: danh sách trace đã sort theo cách tab đang chọn, cây của trace đang chọn, và chẩn đoán; qua `ArcSwap`.
- UI poll 250 ms như hiện tại nhưng chỉ lấy `Arc` của snapshot: không lock, không duyệt span, không sort; chỉ vẽ hàng đang thấy. Đổi cách sort hay trace đang chọn là một yêu cầu gửi tới thread Assembler.
- Tra dòng → span (Main View sang tab) đọc `by_src` trong snapshot, không lock.
- Phần này có lợi cho cả OTLP, làm được trước và độc lập với plugin.

### 10. Số đo của spike (2026-12-19, `spikes/reader-plugin/RESULTS.md`)

1 triệu dòng logcat (158.7 MB, 107 509 span cắt thành 389 648 Chunk), Apple Silicon, file đã trong page cache, wasmtime 51 + Cranelift, epoch interruption bật:

| cách đọc | thời gian | ns/dòng |
|---|---|---|
| regex trên mọi dòng (thay cho đường cũ tách cột lại mọi dòng) | 1.43 s | 1 430 |
| logic plugin chạy native | 138 ms | 138 |
| **plugin WASM, một khối byte mỗi lô** | **255 ms** | **255** |
| plugin WASM, `list<line>` | 355 ms | 355 |

- WASM chậm hơn native khoảng 1.8×, nhanh hơn regex mọi dòng khoảng 5.6×. Một khối byte nhanh hơn một chuỗi mỗi dòng 28 %: giữ quyết định 2.
- Biên dịch Cranelift lần đầu 21 ms; nạp từ cache 0.14 ms; instantiate 0.09 ms; đọc lại một span 7.5 µs.
- Bộ nhớ tuyến tính của plugin đỉnh 2.1 MB.
- Bản build tăng khoảng 12 MB (đã strip).
- `cargo check` cho `x86_64-pc-windows-msvc` qua; **chưa chạy trên Windows**.

- Đo lại Assembler sau nhóm 5 (2026-12-19, bản debug như số cũ, `telemetry_assemble::a_million_spans`): push 1 triệu span 0.198 s (trước 0.19 s); bộ nhớ đỉnh 126 MB (trước ~107 MB); bản ghi `Span` vẫn 72 byte (số dòng là `u16`). Phần tăng thêm là `by_src` một mục mỗi bản ghi kèm số dòng và các trace đã đổi trong lô.

Chốt từ số đo:
- **Cỡ lô**: 4 096 dòng hoặc 1 MB (mỗi lô khoảng 1 ms trong plugin).
- **Giới hạn bộ nhớ** mỗi phiên: 64 MB (gấp 30 lần đỉnh đo được).
- **Giới hạn thời gian** mỗi lô: 1 s theo epoch (tick 10 ms), gấp khoảng 1 000 lần thời gian một lô.
- Regex chỉ là vật thay cho đường cũ; chưa đo chính `parse_uncached` + Telemetry Mapping trên cùng file (đường cũ không đọc được Chunk).

## Risks / Trade-offs

- [wasmtime không build hay không chạy được trên Windows Cloud PC] → Nhóm task 1 là spike kiểm tra trước; dung lượng tăng thêm thì chấp nhận, chỉ ghi lại số đo.
- [Biên dịch plugin bằng Cranelift lần đầu mất thời gian] → Cache module đã biên dịch; spike đo thời gian biên dịch lần đầu.
- [Gọi qua ranh giới WASM tốn CPU] → Một khối byte mỗi lô, bản ghi nhẹ ra, bảng chuỗi; spike đo trên 1 triệu dòng logcat, mục tiêu nhanh hơn cách mapping cũ (vốn tách cột lại toàn bộ file).
- [Plugin trả bản ghi có khoảng dòng sai (vượt lô, chồng nhau)] → Host kiểm khoảng dòng; sai thì bỏ bản ghi và ghi chẩn đoán `plugin: lines out of batch`.
- [Snapshot lớn khi có hàng trăm nghìn trace] → Snapshot giữ danh sách đã sort dạng chỉ số vào mảng summaries dùng chung; chỉ publish khi có thay đổi.
- [Plugin không xác định (cùng dòng cho bản ghi khác) làm chi tiết span lệch với danh sách] → Ghi rõ trong hợp đồng; chi tiết span không khớp span id thì báo "plugin đọc lại không ra span này".
- [Mapping của người dùng mất khi nâng cấp] → Tính năng mới có trong main từ 17/12; báo một lần trên Log Format, chỉ tới "Read with".
- [Plugin chạy lâu làm model chậm] → epoch interruption mỗi lô; quá giờ là lỗi của file đó, không treo thread.

## Migration Plan

- Đọc `log_formats.json` cũ: `otlp` → `reader: Otlp`; `columns` → bỏ, đánh dấu để báo. Lưu lại thì không còn `telemetry`.
- Thư mục `<config>/plugins/` tạo khi cài plugin đầu tiên.
- Rollback: bản cũ đọc `log_formats.json` mới thì bỏ qua trường `reader` lạ, Log Format không có telemetry.

## Open Questions

- Template plugin JS (componentize-js) có làm trong change này không, hay chỉ Rust.
