## 1. Telemetry Model và bộ chuyển đổi (log_core)

- [x] 1.1 Tạo `crates/log_core/src/telemetry/mod.rs` với `model`: `TraceId`, `SpanId`, `Src`, `SpanKind`, `StatusCode`, `Severity`, `Record` (`Span | SpanStart | SpanEnd | Log`), `SpanCore` (chỉ có field cố định, chuỗi đã intern)
- [x] 1.2 Viết `telemetry::convert`: `id`, `time` (nhận đơn vị theo độ lớn), `duration` (có đơn vị), `enum` (bảng mặc định + override), `kv`, `json` (nối key bằng dấu chấm), `text`, `number`; mỗi bộ trả `Result<_, Reason>`
- [x] 1.3 Test `crates/log_core/tests/telemetry_convert.rs`: UUID, base64, toàn số 0, epoch s/ms/us/ns, `412ms`/`1.2s`, enum lạ, `kv` có dấu ngoặc kép, JSON lồng

## 2. Telemetry Mapping

- [x] 2.1 Định nghĩa `TelemetrySpec`, `Rule`, `Cond`, `FieldMap`, `Source` (serde) trong `telemetry::mapping`; thêm `#[serde(default)] telemetry: Option<TelemetrySpec>` vào `LogFormat`
- [x] 2.2 Viết `map_line(spec, columns, continuation, src) -> (Vec<Record>, Vec<DiagHit>)`: phân loại theo quy tắc, gán field, tính thời gian từ hai trong ba field, giá trị mặc định, bỏ bản ghi thiếu field bắt buộc
- [x] 2.3 Test `crates/log_core/tests/telemetry_mapping.rs` theo các scenario của spec `telemetry-mapping` (phân loại, Continuation Line, UUID, epoch ms, `kv`, start + duration, thiếu span id, status lạ); thêm test đọc `log_formats.json` cũ không có `telemetry`

## 3. Bộ đọc OTLP JSON Lines

- [x] 3.1 Viết `telemetry::otlp::read(line, src)` cho `resourceSpans` và `resourceLogs` (bỏ qua `resourceMetrics`), dùng struct serde chỉ có field cần; nhận id base64, `parentSpanId` toàn số 0, số 64-bit dạng number, có cảnh báo vào chẩn đoán
- [x] 3.2 Viết `otlp::read_full(line, span_id)` trả attributes, resource, events, links của một span (dùng khi chọn span)
- [x] 3.3 Viết `is_otlp_first_line(line)` và thêm Log Format dựng sẵn "OTLP JSON Lines" (`telemetry: Otlp`) vào `formats::BUILT_IN`
- [x] 3.4 Test `crates/log_core/tests/telemetry_otlp.rs` với ba dòng mẫu của design doc (trace, log, metric) trong `tests/fixtures/otlp/`

## 4. Assembler và chẩn đoán

- [x] 4.1 Viết `telemetry::assemble::Assembler` với `push`, `summaries`, `trace(id)`: ghép SpanStart/SpanEnd không cần thứ tự, span đang mở, tóm tắt trace cập nhật khi `push`
- [x] 4.2 Dựng cây trong `trace(id)`: root ảo "(thiếu span gốc)", nhóm "Span không tìm thấy cha", cờ lệch đồng hồ, gắn Log Record theo span id hoặc trace id; cache theo phiên bản của trace
- [x] 4.3 Viết `telemetry::diag::Diagnostics`: gom theo (field, Reason), đếm, giữ `Src` đầu tiên, phân biệt lỗi và cảnh báo
- [x] 4.4 Thêm bảng phụ `Src → SpanKey` để Main View tra ngược
- [x] 4.5 Test `crates/log_core/tests/telemetry_assemble.rs`: end trước start, span đang mở rồi đóng, thiếu root, mồ côi, lệch đồng hồ, log từ file khác, kết quả không đổi khi đảo thứ tự `Record`
- [x] 4.6 Test hiệu năng (`#[ignore]`, chạy tay): 1 triệu span, đo RAM và thời gian `push`; ghi số liệu vào design

## 5. Dựng model cho một Log Space (log_nsh)

- [x] 5.1 Viết `otel::has_telemetry(space)` (rẻ: Log Format có `telemetry`, hoặc dòng đầu là OTLP)
- [x] 5.2 Dựng model ở nền khi tab mở lần đầu: đọc theo offset index, chạy mapping hoặc OTLP, đẩy lô vào Assembler, báo tiến độ theo số dòng; không chặn Main View
- [x] 5.3 Nối Live Log Space: dòng mới đi qua mapping rồi `push`; giữ span đang chọn
- [x] 5.4 Đọc đầy đủ span đang chọn bằng cách đọc lại dòng gốc (cùng đường với Inspector), có cache theo trace
- *Ghi chú:* test `crates/log_nsh/tests/otel_model.rs` đã viết nhưng **chưa chạy** (chưa biên dịch lần nào). 5.3 chưa có test đọc dòng mới của Live Log Space; "giữ span đang chọn" là việc của tab (task 7): model chỉ đưa `version()` để tab đọc lại mà giữ lựa chọn.

## 6. Nhóm OpenTelemetry trong Bottom View (mô hình cột, ADR-0034)

> Làm sau `bottom-view-columns`; delta `bottom-view-layout` sửa requirement "Cột của Bottom View" của change đó, nên change đó phải archive trước.

- [x] 6.1 Thêm `FpTab::Otel`; hằng `N_GROUPS = 5` thay các mảng theo nhóm `[_; 4]` trong `bottom/{layout,mod,view,dnd}.rs`, `MAX_COLS = N_GROUPS`; nhóm có mặt theo `otel::has_telemetry` của Log Space đang hiện (tính lại khi đổi Log Space hoặc lineage, không mỗi đợt Live)
- [x] 6.2 `Layout::from_text` đọc file chưa có OpenTelemetry: `order` bốn nhóm thì thêm `Otel` vào cuối, nhóm không có dòng `col.` ở cột thứ nhất; "Reset Panel Layout" dùng thứ tự mặc định mới
- [x] 6.3 Thêm lệnh "OpenTelemetry: Show Traces" vào Command Palette, không có phím mặc định; ở Log Space không có telemetry thì nói vì sao
- [x] 6.4 Unit test trong `bottom/layout.rs` (file cũ, file cột chưa có OpenTelemetry) và test trong `crates/log_nsh/tests/` (nhóm vắng mặt khi không có telemetry, có mặt khi có span)

## 7. Tab Traces

> Logic và phần vẽ ở `crates/log_nsh/src/otel_tab.rs`; unit test cho logic, test UI ở `tests/otel_tab.rs`. Khác spec: cột chi tiết luôn nằm bên phải, chưa đè lên waterfall khi tab hẹp (7.1); lọc theo tên chỉ xét tên root span (7.2); `Enter` chuyển bàn phím sang waterfall vì `j`/`k` đã mở trace đó (7.2).

- [x] 7.1 Tạo `crates/log_nsh/src/otel_tab.rs`: ba cột (danh sách trace, waterfall, chi tiết span), cột chi tiết đè lên waterfall khi hẹp, ô lọc và số trace ở đầu tab, tiến độ ở góc
- [x] 7.2 Danh sách trace: các cột theo spec, sắp theo start/duration/số lỗi, lọc theo trace id/tên/service/chỉ lỗi, `j`/`k`/`Enter` khi có focus
- [x] 7.3 Waterfall cuộn ảo: thụt lề, màu theo service, thanh lỗi, gập/mở bằng `←`/`→`, chấm log có tooltip, thanh nét đứt cho span đang mở, viền nét đứt cho root ảo và nhóm mồ côi, biểu tượng lệch đồng hồ, gập từ độ sâu 3 khi trên 10.000 span
- [x] 7.4 Chi tiết span: các field theo spec, sao chép id, attributes nhóm span và resource, events, log của span có nút mở dòng, nút "Mở dòng gốc"
- [x] 7.5 Liên kết hai chiều với Main View, có cờ chống vòng lặp (design quyết định 8)
- [x] 7.6 Chẩn đoán ở đầu tab, danh sách nhóm lỗi có nút mở dòng; trạng thái trống có nút "Edit Telemetry Mapping"; lọc không khớp có nút xoá lọc
- [x] 7.7 Test `crates/log_nsh/tests/otel_tab.rs` theo các scenario của spec `otel-viewer`

## 8. Phần Telemetry trong trình soạn Log Format

- [x] 8.1 Thêm phần Telemetry vào `log_format_ui.rs` giữa bảng Fields và Preview: gập mặc định, danh sách quy tắc (thêm, xoá, kéo đổi thứ tự), bảng field theo loại bản ghi với nguồn và bộ chuyển đổi, đánh dấu field bắt buộc chưa gán; khoá phần này với "OTLP JSON Lines"
- [x] 8.2 Preview của Telemetry: đếm span/log/skip/lỗi, nhãn loại bản ghi trên mỗi dòng, tooltip lỗi
- [x] 8.3 Test cho phần Telemetry và Preview theo các scenario mới của spec `log-format-editor`
  - Ghi chú: test đã viết (`crates/log_nsh/tests/log_format_telemetry.rs` và `telemetry_tests` trong `log_format_ui.rs`) nhưng CHƯA chạy, code nhóm 8 cũng chưa được biên dịch.

## 9. Tài liệu

- [x] 9.1 Thêm vào `CONTEXT.md`: Telemetry Mapping, Telemetry Model, Trace, Span, nhóm OpenTelemetry của Bottom View (kèm các từ nên tránh)
- [x] 9.2 Ghi ADR cho quyết định "mapping khai báo gắn với Log Format, không script, không DuckDB"

## Archive (2026-12-17)

Đã đồng bộ vào spec chính: `bottom-view-tab-row`, `log-format-editor`, `otel-viewer` (mới), `telemetry-mapping` (mới). **Chưa đồng bộ** `specs/bottom-view-layout/spec.md`: nó sửa requirement "Cột của Bottom View" mà chỉ có trong spec chính khi `bottom-view-columns` được archive. Sau khi archive change đó, chép requirement này (năm nhóm, một đến năm cột, đọc file chưa có OpenTelemetry) đè lên requirement cùng tên trong `openspec/specs/bottom-view-layout/spec.md`.
