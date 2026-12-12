## Context

`right_dock.rs`:

- Dòng đầu mục Filter: `summary` ghi "No conditions — every line shows", "N conditions on", "N conditions, paused"; nút Pause khi có điều kiện.
- Mỗi giá trị: checkbox, text, `fmt_count(n)` căn phải.
- Danh sách "+ Filter by column": tên cột; cột vượt ngưỡng ghi "too many values" và báo "Too many values to filter (at most 1000). Search for it instead.".
- Cuối mục: "Focus Pane: every line (N)" / "Focus Pane: N of M lines".
- Mục Columns: "N shown" ở dòng đầu; mỗi Detected Field kèm số dòng.
- Chip status bar: "Filter · N" / "Filter paused", bấm mở mục Filter (⌘⌥1).

Spec `log-filter` có ba requirement về số đếm ("Hiển thị số giá trị riêng biệt khi chọn cột", "Checkbox giá trị với số dòng", "Số đếm không đổi theo Filter khác"), và "Thẻ Filter dạng tóm tắt" ghi "Mỗi giá trị hiện số dòng căn phải". "Tạm tắt Filter" ghi ngoài sidebar không có chip nào, trong khi `log_nsh` có chip ở status bar.

Người dùng đã chốt: không hiện số ở Filter, Columns, Highlights; thêm Clear all và × cho Time Range; chip chỉ ghi "Filter"; "+N hidden" giữ số.

## Goals / Non-Goals

**Goals:**

- Right dock chỉ còn thứ để chọn và thứ đang chọn.
- Gỡ sạch Filter bằng một cú bấm, hoàn tác được.

**Non-Goals:**

- Không bỏ việc đếm ở bên trong: thứ tự giá trị vẫn theo tần suất.
- Không đổi nhãn "+N hidden" và số ở thanh Find.

## Decisions

### 1. Số đếm chỉ còn là dữ liệu nội bộ

Chỉ mục Filter vẫn tính số dòng của mỗi giá trị khi nạp file, để: sắp giá trị theo tần suất giảm dần (giá trị hay gặp ở trên), chọn dạng viết hay gặp nhất khi gộp giá trị khác hoa thường, và biết cột nào vượt 1000 giá trị. Giao diện không vẽ số nào trong các thứ đó.

Danh sách chọn cột: cột vượt ngưỡng vẫn hiện mờ kèm chữ "too many values" (không kèm con số), và bấm vẫn báo lý do.

### 2. Dòng đầu mục Filter

| Trạng thái | Ghi |
|---|---|
| Không có điều kiện | (không ghi gì) |
| Có điều kiện, đang chạy | (không ghi gì); có nút Pause và "Clear all" |
| Có điều kiện, tạm tắt | "paused"; nút Resume và "Clear all" |

Câu "No conditions — every line shows" chuyển xuống thân mục, là câu trạng thái rỗng khi chưa có cột nào được thêm.

### 3. Bỏ dòng cuối

Xoá dòng "Focus Pane: …". Số dòng qua Filter và Search đọc ở thanh Find của Focus Tab.

### 4. Clear all

Nút chữ "Clear all" ở dòng đầu, chỉ hiện khi Filter có ít nhất một điều kiện hoặc Time Range khác rỗng. Bấm: bỏ mọi giá trị đã tích, mọi Custom Value, đưa mọi cột về chế độ Show only, xoá hai ô Time Range, và bỏ tạm tắt. Các cột đã thêm vào mục vẫn ở lại (đóng lại), để lọc tiếp không phải thêm cột lần nữa. Không hỏi xác nhận; ⌘Z đưa lại đúng trạng thái trước đó.

### 5. × của Time Range

Nút × nhỏ ở cuối hàng Time, chỉ hiện khi ít nhất một ô khác rỗng. Bấm xoá cả hai ô. Có Undo. Đây cũng là cách gỡ Time Range đặt bằng kéo trên histogram.

### 6. Chip status bar

"Filter" khi có điều kiện đang chạy, "Filter paused" khi tạm tắt; không kèm số. Tooltip vẫn mô tả các điều kiện bằng chữ. Hành vi bấm không đổi. Sửa requirement "Tạm tắt Filter" để spec khớp việc `log_nsh` có chip này.

### 7. Mục Columns

Bỏ "N shown" ở dòng đầu (chỗ đó dành cho "Show all" của `columns-follow-log-format`). Mỗi Detected Field chỉ còn tên và công tắc. Thứ tự Detected Field vẫn theo số dòng có field đó, giảm dần.

## Risks / Trade-offs

- [Không còn biết giá trị nào hiếm, giá trị nào nhiều] → Thứ tự theo tần suất vẫn cho biết tương đối; muốn số chính xác thì tích giá trị rồi đọc số ở Focus Tab.
- [Mất số "N of M lines" ngay cạnh chỗ đang lọc] → Bottom View tự mở ở điều kiện Filter đầu tiên, và thanh Find ghi số dòng.
- [Clear all bấm nhầm] → Undo; nút là chữ, không phải icon cạnh nút Pause.

## Open Questions

(không có)
