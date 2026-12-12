## Why

Người dùng muốn ẩn cột ở cả Main View, không chỉ ở Bottom View. ADR-0015 và `CONTEXT.md` đang quy định ngược lại ("Unified Canvas hiện mọi cột, mục Columns chỉ bật tắt cột của Bottom View"), còn `log_nsh` thì đã dùng chung một trạng thái cột (`Ws.cols`) cho cả hai view nhưng chưa trọn: Detected Field chỉ hiện ở Main View, cột MESSAGE tắt được, không có dấu hiệu nào cho biết có cột đang ẩn, và lựa chọn không được nhớ. Change này chốt một quy tắc duy nhất và làm cho đủ.

## What Changes

- **Một công tắc cho mỗi cột, áp dụng cho cả Main View và Bottom View.** Mục Columns ở right dock là nơi duy nhất bật tắt; hai view luôn có cùng bộ cột, cùng thứ tự.
- **TIMESTAMP và MESSAGE luôn hiện.** Công tắc MESSAGE bị bỏ (hiện đang tắt được). **BREAKING** với người đang tắt MESSAGE: cột hiện lại.
- **Detected Field đang bật hiện ở cả hai view** (hiện chỉ Main View vẽ nó).
- **Dấu hiệu cột ẩn**: cuối Column Header của mỗi view có nhãn "+N hidden" khi có cột đang ẩn; bấm vào mở mục Columns.
- **Chuột phải Column Header**: "Hide column" (không có trên TIMESTAMP và MESSAGE) và "Columns…" mở mục Columns.
- **Ẩn chỉ là không vẽ**: Filter, Highlight Rule, Search và Value Color vẫn tính trên cột ẩn.
- **Nhớ theo từng Log Space**, qua lần mở lại app. Công tắc "Source Column" trong Settings vẫn là mặc định cho Log Space mới.
- **Tài liệu**: ADR mới thay phần "Canvas hiện mọi cột" và "Columns chỉ của Focus Pane" của ADR-0015; sửa các định nghĩa Parsed View, Unified Canvas, Column Header, Bottom View, Source Column trong `CONTEXT.md`.

**Ngoài phạm vi:**
- Đổi thứ tự hay đổi tên cột (đã bỏ ở ADR-0015, giữ nguyên).
- Hai bộ công tắc riêng cho từng view (đã cân nhắc và loại).
- Ghim cột, kéo giãn, Auto-fit: không đổi.

## Capabilities

### New Capabilities

- `column-visibility`: bật tắt cột bằng một công tắc cho cả Main View và Bottom View, cột nào luôn hiện, dấu hiệu cột ẩn, menu của Column Header, và việc nhớ theo Log Space.

### Modified Capabilities

(không có: `log-name-column` đã ghi công tắc trong mục Columns, nhớ theo Log Space và Filter giữ hiệu lực khi ẩn, khớp với quy tắc mới)

## Impact

- `crates/log_nsh/src/state.rs` (`Cols`): bỏ `message`; trạng thái cột gắn với Log Space thay vì cả cửa sổ.
- `crates/log_nsh/src/right_dock.rs`: mục Columns bỏ công tắc MESSAGE, MESSAGE ghi "always shown" như TIMESTAMP đang ghi "pinned".
- `crates/log_nsh/src/grid.rs` (`column_header`, `parsed_row`), `crates/log_nsh/src/focus_pane.rs` (`row`, header): Bottom View vẽ Detected Field; nhãn "+N hidden"; menu chuột phải của header.
- Nơi lưu trạng thái của Log Space (cùng chỗ Filter và Focus Tab được nhớ): thêm bộ cột đang bật.
- `crates/log_nsh/tests/`: `smoke.rs` (đang bấm `col-module`), `focus_pane.rs`, test mới cho cột.
- `docs/adr/` (ADR mới), `CONTEXT.md`.
