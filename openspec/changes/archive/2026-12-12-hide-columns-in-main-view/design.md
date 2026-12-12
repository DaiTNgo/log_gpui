## Context

Tài liệu và code đang nói hai điều khác nhau.

**Tài liệu** (ADR-0015, `CONTEXT.md`): Unified Canvas hiện mọi cột, người dùng không ẩn được; mục Columns chỉ bật tắt cột của Bottom View. ADR ghi kèm một ngoại lệ: Detected Field chỉ được đọc khi công tắc của nó bật, nên Canvas cũng chỉ hiện nó khi đó.

**Code `log_nsh`**:

- `Ws.cols: Signal<Cols>` (`source`, `level`, `module`, `message`) và `Ws.det_cols` là trạng thái của cả cửa sổ.
- Main View đọc cả hai: `grid::column_header(w.cols.get(), w.merged(), &w.det_cols.get())` và `parsed_row(.., c, m, .., &det)`.
- Bottom View đọc `cols` nhưng truyền `&[]` cho Detected Field (`focus_pane.rs`), nên không vẽ chúng.
- Chỉ `source` có mặc định từ Settings (`sourceCol`); các công tắc khác và `det_cols` mất khi tắt app.
- Column Header không có menu chuột phải, không có dấu hiệu cột ẩn.

Vậy "một công tắc cho cả hai view" đã đúng với bốn cột cố định. Việc còn lại là làm cho nhất quán và ghi lại quyết định.

## Goals / Non-Goals

**Goals:**

- Hai view luôn có cùng bộ cột; không còn ngoại lệ Detected Field.
- Không thể ẩn đến mức view không còn gì để đọc.
- Người dùng luôn biết có cột đang ẩn và mở lại được trong một bước.
- Lựa chọn cột đi theo Log Space, vì mỗi loại log cần bộ cột khác nhau.

**Non-Goals:**

- Không thêm đổi thứ tự, đổi tên cột.
- Không đổi cách Detected Field được đọc (vẫn chỉ đọc khi bật).
- Không đổi cột của `log_gpui` (crate cũ).

## Decisions

### 1. Một trạng thái cột cho mỗi Log Space, hai view cùng đọc

Giữ một nguồn (`Cols` + danh sách Detected Field đang bật), chuyển từ cấp cửa sổ sang cấp Log Space. Khi đổi tab, signal của cửa sổ nhận trạng thái của Log Space vừa mở, như Filter đang làm.

Cân nhắc khác: hai bộ công tắc (một cho mỗi view). Loại theo quyết định của người dùng: mỗi cột có bốn trạng thái và phải nhớ ẩn ở đâu.

### 2. TIMESTAMP và MESSAGE không có công tắc

Bỏ field `message` khỏi `Cols`. Trong mục Columns, MESSAGE ghi chú "always shown" ở chỗ công tắc, cùng kiểu TIMESTAMP đang ghi "pinned". MESSAGE là phần co giãn (`flex_1`) của hàng; ẩn nó thì hàng chỉ còn các ô hẹp.

Cân nhắc khác: cho tắt MESSAGE nhưng chặn khi nó là cột cuối. Loại, vì quy tắc "trừ khi" khó đoán hơn quy tắc "luôn hiện".

### 3. Bottom View vẽ Detected Field

`focus_pane::row` và header của nó nhận danh sách Detected Field đang bật, vẽ theo đúng thứ tự Main View (built-in, từ Log Format, rồi Detected). Giá trị lấy cùng đường với `parsed_row`.

Hệ quả: ngoại lệ ghi trong ADR-0015 ("Canvas không hiện được field mà Focus Pane ẩn") không còn là ngoại lệ, mà là quy tắc chung.

### 4. Dấu hiệu "+N hidden" ở cuối Column Header

Nhãn nhỏ căn phải trong ô MESSAGE của header, ở cả hai view. N đếm cột cố định đang tắt (SOURCE chỉ tính khi Log Space có từ hai file) và Log Name nếu đang tắt sau khi đã từng bật. Detected Field chưa bật **không** tính: chúng tắt từ đầu, tính vào thì gần như file nào cũng báo có cột ẩn.

Bấm nhãn mở right dock ở mục Columns (dùng `show_panel(w, Panel::Columns)`).

### 5. Menu chuột phải của Column Header

Hai mục: "Hide column" và "Columns…". "Hide column" không có trên TIMESTAMP và MESSAGE. Với Detected Field, "Hide column" tắt công tắc của nó (field đó thôi được đọc, như khi tắt trong mục Columns).

Ẩn cột có Undo (⌘Z) như các thao tác khác trên view; không hỏi lại.

### 6. Ẩn không ảnh hưởng tính toán

Filter, Highlight Rule, Search, Value Color và Level Marker đọc giá trị từ Line Index và text của dòng, không từ cột đang vẽ. Với cột cố định điều này đã đúng. Với Detected Field, tắt công tắc là thôi đọc field (giữ nguyên hành vi của ADR-0015: điều kiện trên nó không khớp gì và được giải thích "column no longer read").

### 7. Nhớ theo Log Space

Lưu cùng chỗ với Filter và Focus Tab của Log Space. Log Space mới lấy mặc định: LEVEL, MODULE bật; SOURCE theo Settings `sourceCol`; Detected Field tắt. Đổi `sourceCol` trong Settings chỉ đổi mặc định cho Log Space mới và Log Space đang mở chưa từng tự đổi SOURCE.

### 8. ADR và CONTEXT.md

ADR mới (số kế tiếp trong `docs/adr/`) ghi: thay hai đoạn của ADR-0015 ("Columns chỉ của Focus Pane", "Unified Canvas hiện mọi cột"); phần "Log Format là cách duy nhất định nghĩa cột" giữ nguyên. Thêm dòng "Partly superseded by" ở đầu ADR-0015.

## Risks / Trade-offs

- [Người dùng ẩn cột rồi quên, tưởng log không có cột đó] → Nhãn "+N hidden" ở cả hai view, bấm một lần để mở Columns.
- [Người đang tắt MESSAGE thấy cột hiện lại] → Trạng thái đó trước đây không được lưu, nên chỉ ảnh hưởng phiên đang chạy.
- [Bottom View hẹp, thêm Detected Field làm chật] → Detected Field tắt từ đầu; Bottom View cuộn ngang như Main View.
- [Ẩn cột đang ghim (Sticky Column)] → Cột ẩn thôi ghim; khi hiện lại nó không tự ghim. Ghi rõ trong spec.
- [Chuyển trạng thái từ cửa sổ sang Log Space đụng nhiều chỗ đọc `w.cols`] → Giữ signal ở `Ws`, chỉ nạp và lưu khi đổi tab, để các chỗ đọc không phải sửa.

## Migration Plan

Không có dữ liệu cũ cần chuyển: trạng thái cột trước đây không được lưu (trừ `sourceCol` trong Settings, vẫn dùng làm mặc định).

## Open Questions

- Log Name Column: `log_nsh` hiện chưa có công tắc cho nó trong mục Columns (`Cols` không có field). Thêm trong change này hay để change của `log-name-column`? Đề xuất: để riêng, change này chỉ bảo đảm khi nó có thì tuân theo cùng quy tắc.
