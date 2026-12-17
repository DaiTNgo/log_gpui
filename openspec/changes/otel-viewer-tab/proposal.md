## Why

Log của người dùng đã có đủ thông tin OpenTelemetry (trace id, span id, span cha, thời gian bắt đầu/kết thúc, status, attribute), nhưng ở định dạng riêng của từng hệ thống chứ không phải OTLP. Vì vậy hiện giờ chỉ đọc được từng dòng trong Main View: không dựng được cây span, không thấy span nào chậm hay lỗi, và không nối được log với span đã ghi ra nó. App đã có Log Format để tách mỗi dòng thành cột. Thiếu một lớp đổi các cột đó thành span/log theo model OTel, và một chỗ để vẽ kết quả.

## What Changes

- **Telemetry Model mới** (trong `log_core`): Span, Log Record, Trace và Resource theo model dữ liệu OTel. Mỗi bản ghi giữ Source File và số dòng đã sinh ra nó.
- **Telemetry Mapping mới**, khai báo và gắn vào một Log Format: quy tắc phân loại dòng (span đủ, span bắt đầu, span kết thúc, log, bỏ qua), cách gán mỗi field OTel từ cột, phần JSON trong cột, hằng số hoặc tên Source File, và bộ chuyển đổi chọn từ một danh sách đóng (id hex/uuid/base64, thời gian ISO/epoch, duration có đơn vị, bảng enum cho kind/status/severity, attribute dạng `k=v` hoặc JSON). Không có script.
- **Bộ đọc OTLP JSON Lines dựng sẵn**: file OTLP chuẩn tự đọc được mà không cần viết mapping. Có thêm một Log Format dựng sẵn "OTLP JSON Lines".
- **Assembler**: ghép span bắt đầu/kết thúc theo span id, gom span theo trace, dựng cây, tạo root ảo khi thiếu root, gom span mồ côi, đánh dấu lệch đồng hồ, gắn Log Record vào span. Không phụ thuộc thứ tự dòng và nhận dữ liệu dần dần (Live Log Space).
- **Chẩn đoán mapping**: đếm lỗi theo field và lý do, kèm dòng ví dụ mở được trong Main View.
- **Nhóm "OpenTelemetry" mới trong Bottom View** với tab Traces: danh sách trace, waterfall của trace đang chọn và chi tiết span. Bấm span thì Main View nhảy tới dòng gốc. Dòng đang chọn ở Main View có trace id thì tab chọn đúng span đó. Nhóm chỉ có mặt khi Log Space có dữ liệu telemetry, giống cách Terminal chỉ có trên Live Log Space theo một Device.
- **Trình soạn Log Format có thêm phần Telemetry** để soạn mapping, kèm số dòng ra được span/log và số lỗi trên Preview.
- Bottom View có **năm** phần thay vì bốn. Thứ tự mặc định thành `Focus, Bookmarks, Terminal, Inspector, OpenTelemetry`. File `bottom_view.tsv` cũ (bốn phần) vẫn đọc được: phần mới được thêm vào cuối, ở Tab.
- Chưa có trong change này: Metrics, Tổng quan với thẻ "Đáng xem", So sánh trace, "Vì sao nhóm này chậm?". Các phần này để cho change sau.

## Capabilities

### New Capabilities
- `telemetry-mapping`: Telemetry Mapping gắn với Log Format, bộ chuyển đổi, bộ đọc OTLP dựng sẵn, Assembler (ghép span, dựng cây, root ảo, span mồ côi, lệch đồng hồ, gắn log) và chẩn đoán lỗi mapping.
- `otel-viewer`: nhóm OpenTelemetry của Bottom View: tab Traces (danh sách trace, waterfall, chi tiết span), liên kết hai chiều với Main View, lúc nào dữ liệu được dựng, và trạng thái khi không có dữ liệu hoặc có lỗi.

### Modified Capabilities
- `bottom-view-layout`: "Ba chỗ đặt của một phần" thêm phần OpenTelemetry, có năm phần, và thứ tự mặc định đổi.
- `bottom-view-tab-row`: "Mỗi nhóm một khung" thêm nhóm OpenTelemetry vào danh sách nhóm. Nhóm này không có khung khi Log Space không có dữ liệu telemetry.
- `log-format-editor`: "Bố cục trình soạn" thêm phần Telemetry vào thân trình soạn, sau Fields và trước Preview; thêm requirement cho phần Telemetry và cho Preview của Telemetry.

## Impact

- `crates/log_core/src/telemetry/` (mới): `model`, `convert`, `mapping`, `otlp`, `assemble`, `diag`.
- `crates/log_core/src/log_format.rs`: `LogFormat` có thêm trường `telemetry` (tuỳ chọn, `#[serde(default)]`), nên `log_formats.json` cũ vẫn đọc được.
- `crates/log_nsh/src/formats.rs`: thêm Log Format dựng sẵn "OTLP JSON Lines".
- `crates/log_nsh/src/bottom/{layout,mod,view,dnd}.rs`: `FpTab::Otel`, các mảng `[_; 4]` thành `[_; 5]`, đọc `bottom_view.tsv` cũ.
- `crates/log_nsh/src/otel_tab.rs` (mới): vẽ tab Traces. `log_format_ui.rs`: phần Telemetry.
- Test mới: `crates/log_core/tests/telemetry_*.rs`, `crates/log_nsh/tests/otel_tab.rs`. Sửa `crates/log_nsh/tests/bottom_view.rs` cho năm phần.
- Không thêm dependency (dùng `serde_json` có sẵn; không dùng DuckDB).
- Đụng cùng file với change `bottom-view-drop-preview` (`bottom/dnd.rs`, `bottom/view.rs`). Cần làm xong một trong hai trước rồi mới làm change còn lại.
- `CONTEXT.md`: thêm các thuật ngữ Telemetry Mapping, Telemetry Model, Trace, Span, OpenTelemetry (nhóm Bottom View).
