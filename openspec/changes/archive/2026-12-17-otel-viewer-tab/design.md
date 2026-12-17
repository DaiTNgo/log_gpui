## Context

- log_nsh là app; log_core là phần lõi dùng chung, không có nsh. Mỗi dòng của file được Log Format (template `%{TOKEN:field}`) tách thành cột, rồi được index theo offset và đọc dần (hướng big-file: một đường đọc, mọi thứ hiện dần, tab dựng lười).
- Log của người dùng đã có đủ thông tin OTel nhưng ở định dạng riêng. Hiện chưa có file mẫu, nên mapping phải là cấu hình người dùng tự viết, không phải code viết riêng cho một format.
- Bottom View có cố định bốn nhóm (`FpTab`, `KINDS: [FpTab; 4]`, các mảng `[_; 4]` trong `Bottom`, `bottom_view.tsv`) xếp thành cột (change `bottom-view-columns`, ADR-0034).
- Máy đích gồm cả Windows Cloud PC không có GPU (WARP), nên waterfall phải nhẹ khi vẽ.
- Design doc UX gốc ("OpenTelemetry Viewer: thiết kế UX", 16/12/2026) mô tả một app riêng có 8 màn hình. Change này chỉ lấy phần Trace view, Chi tiết span và một bản gọn của Explore, rồi đặt chúng vào một tab.

## Goals / Non-Goals

**Goals:**
- Một Telemetry Model duy nhất mà tab OTel đọc. Mọi định dạng vào (OTLP, log tự viết) đều đổ vào model này.
- Telemetry Mapping khai báo, gắn với Log Format, người dùng sửa được, không có script.
- Đọc file OTLP JSON Lines chuẩn mà không cần mapping.
- Tab Traces: danh sách trace, waterfall, chi tiết span, liên kết hai chiều với Main View.
- Mở file 100 MB: danh sách trace có dòng đầu tiên trong vài giây, Main View không bị chặn.

**Non-Goals:**
- Metrics (dòng `resourceMetrics` bị bỏ qua), Tổng quan với thẻ "Đáng xem", So sánh trace, "Vì sao nhóm này chậm?", critical path, flame graph, service graph.
- Mapper code cho Zipkin hoặc Jaeger JSON: chỉ thêm khi có nhu cầu thật.
- Tự suy ra span từ log không có span id (ghép theo nội dung, đoán duration).
- DuckDB hay bất kỳ cơ sở dữ liệu nhúng nào.
- Lưu Telemetry Model xuống đĩa giữa các lần mở.

## Decisions

### 1. Bốn lớp: Log Format → Telemetry Mapping → Assembler → Telemetry Model

```
 dòng ──Log Format──▶ cột ──Telemetry Mapping──▶ Record* ──Assembler──▶ Telemetry Model ──▶ tab Traces
                 └──(OTLP)──── otlp::read ─────▶ Record*
```

`Record` là `Span | SpanStart | SpanEnd | Log`, luôn kèm `Src { file: FileId, line: u64 }`. Mapping là hàm thuần: một dòng thành các `Record` của nó, không có trạng thái. Mọi việc cần nhiều dòng (ghép span, dựng cây, gắn log) nằm trong Assembler. Nhờ vậy mapping test được bằng một dòng, còn Assembler test được bằng danh sách `Record` mà không cần file.

*Cách khác đã cân nhắc:* để mapping tự ghép start/end. Bỏ cách này vì mapping sẽ có trạng thái, và phải chạy đúng thứ tự dòng, trong khi Log Space trộn nhiều file và Live đọc không theo thứ tự.

### 2. Mapping là dữ liệu, lưu trong `LogFormat`

`LogFormat` có thêm `#[serde(default)] telemetry: Option<TelemetrySpec>`:

```
TelemetrySpec = Otlp                          // chỉ dùng cho Log Format dựng sẵn
              | Columns { rules: Vec<Rule>, span: FieldMap, log: FieldMap,
                          enums: EnumOverrides }
Rule      = { when: Option<Cond>, kind: Span|SpanStart|SpanEnd|Log|Skip }
Cond      = { column, op: Eq|Contains|Glob, value }
FieldMap  = target → { from: Column(name) | JsonPath(column, path) | Const(v) | SourceFile,
                       convert: Id|Time{unit?}|Duration{unit?}|Enum|Kv|Json|Text|Number }
```

Bộ chuyển đổi là danh sách đóng, viết trong `telemetry::convert`. Mỗi bộ chuyển đổi trả về `Result<Value, Reason>`, với `Reason` là một enum để chẩn đoán gom được theo lý do.

*Cách khác đã cân nhắc:* lưu mapping ở file riêng để dùng chung cho nhiều format. Bỏ cách này vì mapping gọi cột bằng tên, nên chỉ có nghĩa với đúng template đó. Script (Rhai/Lua): bỏ vì khó chẩn đoán, khó giữ an toàn, và cần thêm dependency.

### 3. Chọn bộ đọc OTLP

Một file đi qua bộ đọc OTLP khi Log Format của nó là "OTLP JSON Lines" (dựng sẵn, `telemetry: Otlp`, template `%{GREEDY:message}`, không có glob), **hoặc** khi dòng không rỗng đầu tiên bắt đầu bằng `{"resource(Spans|Logs|Metrics)"`. Điều kiện thứ hai dùng để file `*.jsonl` khớp glob của Log Format "JSON lines" vẫn được đọc đúng mà người dùng không phải đổi format. `otlp::read` hiện parse cả dòng bằng `serde_json::Value` và trả bản ghi đầy đủ; Assembler chỉ giữ phần nhẹ (quyết định 5). Nếu đo thấy chậm khi index file lớn, đổi sang struct serde chỉ có field cần.

### 4. Assembler chạy dần, không cần thứ tự

```
Assembler {
  traces: HashMap<TraceId, TraceBuild>,
  open:   HashMap<(TraceId, SpanId), Partial>,     // SpanStart/SpanEnd chưa có cặp
  logs_by_span: HashMap<(TraceId, SpanId), Vec<LogRef>>,
  diag:   Diagnostics,
}
push(Record)         // O(1) trung bình
trace(id) -> Trace   // dựng cây, root ảo, span mồ côi, lệch đồng hồ: lúc cần, cache theo phiên bản của trace
summaries() -> &[TraceSummary]   // cho danh sách trace, cập nhật khi push
```

Cây span chỉ được dựng cho trace đang mở, vì danh sách trace chỉ cần tóm tắt (root, start, duration, số span, số lỗi). Tóm tắt được cập nhật mỗi lần `push`. Khi chưa biết root, tóm tắt tạm dùng span có start sớm nhất.

### 5. Index nhẹ, đọc lười

Lúc dựng, mỗi Span chỉ giữ phần cố định: ids, name (đã intern), kind, status code, start, end, service (đã intern), `Src`. Mục tiêu khoảng 80–100 byte mỗi span. Attributes, events, status message và body của log **không** được giữ: khi chọn một span, app đọc lại dòng gốc qua offset index sẵn có rồi chạy mapping lần nữa để lấy đầy đủ. Như vậy file 100 MB, khoảng 1 triệu span, chiếm cỡ 100 MB RAM thay vì vài GB.

*Cách khác đã cân nhắc:* giữ mọi thứ trong RAM. Đơn giản hơn nhưng không chịu nổi file lớn. Lưu ra DuckDB: là dependency C++ nặng, và đi ngược quyết định "không thêm dependency".

### 6. Dựng lười, chạy nền, hiện dần

Telemetry Model của một Log Space chỉ được dựng khi cần (quyết định trong spec `otel-viewer`). Để biết nhóm có mặt hay không, app chỉ cần biết "có ít nhất một Span", nên kiểm tra rẻ: Log Format có `telemetry`, hoặc dòng đầu là OTLP. Việc dựng đầy đủ chỉ bắt đầu khi tab mở lần đầu. Luồng dựng chạy ở nền theo cùng cách các scan khác của Log Space đang chạy (lock-free scan trong `cb2ecceb`), đẩy `Record` vào Assembler theo lô và báo tiến độ theo số dòng. Live Log Space nối vào đường dòng mới tới sẵn có, nên mỗi dòng mới đi qua mapping rồi `push`.

*Ghi chú khi làm (nhóm 5, `crates/log_nsh/src/otel.rs`), chỗ khác với mô tả trên:*

- Luồng dựng là một `std::thread` riêng cho mỗi model, không phải `Scanner`/`blocking` của `search.rs`: module không dùng nsh nên test được không cần cửa sổ, và tab (task 7) chỉ cần đọc `Model::progress()`/`version()` theo nhịp của nó. Bỏ `Model` (hoặc `otel::forget(lineage)`) thì luồng dừng ở lô kế tiếp.
- Dòng được đọc **không qua Row Cache** (như các scan của `cb2ecceb`): thêm `IndexedFile::parse_uncached` (parse theo Log Format) và `IndexedFile::raw_lines` (chỉ text, kèm cờ Continuation Line) vào log_core, cùng hàm bọc trên `ParsedFile`. Khi chọn span, `records_at`/`full_span` đọc lại dòng bằng `entries_in` (qua Row Cache, như Inspector).
- Log Format dùng cho mapping của một file là Log Format của file khi hiện riêng (`Space::alone_reading`, của Source File), nếu không có thì của Log Space. Nếu nó khác format Log Space đang đọc, file được đọc lại riêng (`Space::own_parsed`, chặn, chạy ở luồng model). Với Live Log Space nhiều file khác format, việc này lặp lại ở mỗi bản dựng mới (chi phí chưa đo).
- Cột mà mapping thấy: `timestamp`, `level`, `module`, `message` (ô cố định) rồi các field của dòng (`LogEntry::fields`). Field có tên trùng ô cố định khác (`time`, `requestId`) không có trong danh sách.
- OTLP thắng Columns: file có dòng đầu là OTLP luôn đi qua bộ đọc OTLP, kể cả khi Log Format của nó có mapping Columns.
- Live: dòng cuối của file OTLP, và dòng cha cuối cùng (với các Continuation Line sau nó) của file Columns, chờ tới bản dựng sau, vì dòng cuối còn có thể đang được ghi hoặc còn thêm Continuation Line. Hệ quả: span ở dòng cuối của file Live chỉ hiện khi có dòng mới. Nên `lines_read` của Live thường nhỏ hơn `lines_total` một nhóm; tab xét `Phase`, không so hai số này.
- `has_telemetry` không kiểm tra "có ít nhất một Span": chỉ xét Log Format và dòng đầu (cache theo lineage của Log Space và file). Nhóm có thể có mặt mà tab trống; tab hiện trạng thái trống kèm chẩn đoán.
- Model được giữ theo lineage của Log Space (`otel::model_for`): bản dựng `appended` cùng lineage đi qua `Model::follow`, chỉ đọc dòng mới; Log Space đọc lại từ đầu (lineage khác) thì dựng model mới.
- Bộ nhớ đệm span đọc đầy đủ chỉ giữ một trace, trace được hỏi gần nhất.

### 7. Bottom View năm phần

Thêm `FpTab::Otel`. Bottom View giờ là các cột (ADR-0034, change `bottom-view-columns`): các mảng theo nhóm (`slot`, `order`, `group_at`, `group_refs`, `rail_dx`, `present`) dùng hằng `N_GROUPS = 5`, và `MAX_COLS = N_GROUPS` (mỗi nhóm có thể ở một cột riêng). Nhóm có mặt hay không theo cùng cách với Terminal: `bottom::present` đọc một signal `otel_here`, mà một effect đặt bằng `otel::has_telemetry(space)` chỉ khi Log Space đang hiện hoặc lineage của nó đổi, không mỗi đợt Live. `Layout::from_text` đọc file chưa có OpenTelemetry: nhóm thiếu trong `order` thêm vào cuối, nhóm không có dòng `col.` ở cột thứ nhất. Change này chỉ thêm vào luồng kéo thả, không đổi nó.

### 8. Liên kết với Main View không tạo vòng lặp

Tab giữ `selected: Option<(TraceId, SpanId)>`. Chọn span trong tab thì gọi `go_to_line(src)` của Main View, kèm cờ `from_otel` trong lượt đó. Khi dòng hiện tại của Main View đổi, tab chỉ phản ứng nếu cờ không bật, rồi tra `Src → (TraceId, SpanId)` qua một bảng phụ `HashMap<Src, SpanKey>`, dựng cùng lúc với model. Với Log Record có trace id, tab đọc dòng và chạy mapping cho riêng dòng đó.

### 9. Waterfall vẽ những gì đang thấy

Waterfall là một danh sách cuộn ảo, mỗi hàng là một span đã làm phẳng theo trạng thái gập/mở. Mỗi hàng chỉ vẽ một hình chữ nhật và một dòng chữ, không có hiệu ứng. Chấm log là các hình chữ nhật 3 px. Không có minimap trong change này. Cách dựng hàng dùng lại `grid.rs` và `focus_pane.rs` nếu được.

## Risks / Trade-offs

- [Mapping khai báo không đủ cho định dạng thật của người dùng, vì chưa có mẫu] → Danh sách bộ chuyển đổi được thiết kế để mở rộng: thêm một bộ là thêm một nhánh enum kèm test. Khi có mẫu thật, viết fixture trong `crates/log_core/tests/fixtures/` và thêm bộ chuyển đổi còn thiếu trước khi làm UI của tab.
- [Đọc lại dòng gốc khi chọn span chậm với file nén hoặc file từ xa] → Dùng đúng đường đọc theo offset mà Inspector đang dùng. Cache kết quả đọc đầy đủ của span đang chọn và các span cùng trace.
- [RAM với trace cực lớn hoặc file nhiều triệu span] → Intern chuỗi, giữ field cố định, giới hạn ở test hiệu năng: 1 triệu span không vượt 150 MB.
  - Đo ngày 17/12/2026 (`telemetry_assemble::a_million_spans`, bản debug, 50.000 trace × 20 span): `push` 1 triệu span mất 0,35 s, RSS đỉnh **~480 MB**, **chưa đạt** mục tiêu 150 MB. Hướng giảm khi cần: bỏ `HashMap<SpanId, SpanCore>` theo trace để dùng `Vec` có sắp xếp, bỏ `by_src` (tra ngược bằng tìm kiếm nhị phân trên `Vec<(Src, SpanKey)>` đã sắp), gộp `Option<u64>` thành `u64` có giá trị đặc biệt.
  - Đã giảm ngày 17/12/2026: mỗi span giữ một bản ghi nội bộ cố định 72 byte (không `Option`, không `Arc`: cờ cho các trường có thể thiếu, tên và service là số vào bảng intern) trong một kho chung tăng theo từng khối 8.192 span nên không bao giờ phải chép lại khi lớn; mỗi trace chỉ giữ `Vec<u32>` số thứ tự span trong kho, có chỉ mục `SpanId` chỉ khi trace quá 32 span; `by_src` thay bằng danh sách theo từng Source File sắp theo dòng (16 byte/dòng, tìm nhị phân, dòng đến đúng thứ tự thì chỉ thêm vào cuối). `SpanCore` chỉ được dựng khi xuất (summary, cây của trace được hỏi). API công khai không đổi. Đo lại cùng test, cùng cách (`/usr/bin/time -l`, bản debug): `push` 1 triệu span **0,19 s**, RSS đỉnh **~107 MB** (peak footprint ~102 MB), **đạt** mục tiêu 150 MB.
- [Phát hiện OTLP theo dòng đầu sai khi file trộn OTLP với log thường] → Chỉ xét dòng đầu. File trộn phải chọn Log Format "OTLP JSON Lines"; dòng không phải OTLP khi đó vào chẩn đoán.
- [Đụng file với `bottom-view-drop-preview`] → Ghi rõ trong proposal; khuyên làm xong change đó trước.
- [Phím `j`/`k`/`←`/`→` trùng phím của Main View] → Các phím này chỉ có tác dụng khi focus đang ở trong tab Traces, theo cách Bottom View đang chia focus.

## Migration Plan

- `log_formats.json`: trường mới là tuỳ chọn, nên file cũ đọc được ngay. Bản cũ mở file mới thì bỏ qua trường lạ (`serde` không có `deny_unknown_fields`; cần kiểm tra lại khi làm).
- `bottom_view.tsv`: bốn phần được đọc thành năm phần (quyết định 7). Bản cũ đọc file năm phần thì bỏ qua `Otel`; cần một test xác nhận điều đó.
- Không cần migrate dữ liệu nào khác.

## Open Questions

- Tên tab: "Traces" hay "OpenTelemetry"? Spec đang dùng nhóm "OpenTelemetry" với một tab "Traces", để sau này thêm tab "Metrics" vào cùng nhóm.
- Có cần chọn cột bằng chuột ngay trong Preview (bấm vào phần đã tô của dòng để gán field) không, hay chỉ chọn từ danh sách cột?
- Bảng enum mặc định cho severity: theo bảng `level` hiện có của app, hay theo `SeverityNumber` 1–24 của OTel?
- Trình soạn Telemetry (nhóm 8) đã chọn cách đơn giản, cần xác nhận:
  - Đổi thứ tự quy tắc bằng nút ↑/↓ trên mỗi dòng, chưa kéo thả như spec ghi ("kéo đổi thứ tự").
  - Bảng field: Span start/Span end dùng chung bảng "Span fields" với Span (cùng danh sách `span` của `ColumnsSpec`); attributes có thể có nhiều nguồn, mỗi nguồn một dòng.
  - Field bắt buộc: trace id, span id; name (khi có quy tắc → Span); start/end theo loại (có end + duration thì start coi như đã có, và ngược lại). Time và body của Log Record coi như đã gán khi template có cột `timestamp`/`message` (bộ đọc tự lấy).
  - Quy tắc mới: mapping chưa có quy tắc thì thêm "any line → Log"; sau đó thêm "message contains … → Span" đặt trước quy tắc "any line" đầu tiên.
  - Preview: một dòng template không khớp được map như chỉ có cột `message`; "skipped" đếm dòng Skip không lỗi, "error" đếm dòng có ít nhất một lỗi (cảnh báo không tính). Nhãn trên dòng lỗi là "‹loại› · error", tooltip ghi "field: lý do".
  - Chưa có chỗ sửa bảng enum (`enums` của `ColumnsSpec`) trong trình soạn; giữ nguyên những gì có trong file.
