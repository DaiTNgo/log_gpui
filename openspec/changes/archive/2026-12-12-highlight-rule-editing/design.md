## Context

`filter_hl.rs` và `right_dock.rs`:

- `Rule { id, kind, text, color, on }`; `parse_rule(id, typed, color, columns)` đọc `COLUMN = value` (hoặc `COLUMN: value`) cho một cột của Log Space, nếu không thì là một Search Expression trên cả dòng; lỗi: "Type a column value (LEVEL = ERROR) or words to find".
- Mục Highlights: ô "New rule" (placeholder "LEVEL = ERROR, or timeout && payment"), hàng ô màu `RULE_COLORS`, nút "New rule"; danh sách rule: ô màu (tĩnh), chữ, công tắc (`flip_rule`), nút × (`remove_rule`). Bên dưới là "Text Highlights  H".
- `paint(rules, rows, idx)` trả về màu cho mỗi hàng; chưa xác nhận rule nào thắng khi nhiều rule khớp, và chưa xác nhận rule được lưu theo Project hay theo cửa sổ.

Spec `highlight-rule`: "Thứ tự ưu tiên" (rule trên cùng thắng, kéo thả đổi thứ tự), "Highlight Rule thuộc Project", "Mục Highlights" (form chọn cột, số hàng khớp, xoá bằng menu hoặc "⋯").

## Goals / Non-Goals

**Goals:**

- Sửa một rule không phải làm lại nó.
- Biết chắc rule nào thắng, và đổi được.
- Spec mô tả đúng mục Highlights của `log_nsh`.

**Non-Goals:**

- Không đổi cú pháp điều kiện của rule.
- Không gộp Highlight Rule và Text Highlight.

## Decisions

### 1. Sửa điều kiện tại chỗ

Double click phần chữ của một rule biến nó thành ô nhập chứa `rule.text`. Enter chạy `parse_rule` với id và màu cũ: hợp lệ thì thay `kind` và `text`, giữ vị trí, màu và trạng thái bật tắt. Không hợp lệ thì ô ở lại, viền lỗi, và ghi câu lỗi của `parse_rule` dưới ô. Esc hoặc bấm ra ngoài huỷ. Để rỗng rồi Enter không xoá rule (báo cùng câu lỗi); xoá vẫn bằng nút ×.

### 2. Đổi màu tại chỗ

Ô màu của rule bấm được: mở một hàng ô màu `RULE_COLORS` ngay dưới hàng rule, màu đang dùng có viền. Bấm một màu thì đổi và đóng; Esc đóng.

### 3. Thứ tự ưu tiên

`rules` là danh sách có thứ tự; `paint` duyệt từ trên xuống và lấy rule đầu tiên đang bật mà khớp. Rule mới thêm vào cuối. Kéo cả hàng rule lên xuống để đổi thứ tự (tay nắm hiện khi rê chuột); thả thì tô lại. Rule đang tắt vẫn giữ vị trí và kéo được.

### 4. Thuộc về Project

Rule lưu theo Project (cùng nơi Text Highlight đang lưu), nạp khi mở Project, ghi khi danh sách đổi. Mọi Log Space của Project dùng chung danh sách. Rule `COLUMN = value` mà Log Space đang xem không có cột đó: không khớp dòng nào ở Log Space đó, và hàng của nó trong mục Highlights hiện mờ kèm tooltip "This Log Space has no column COLUMN". Nếu hiện rule đang lưu theo cách khác, lần chạy đầu chuyển các rule đang có vào Project hiện tại.

### 5. Không có số đếm

Hàng rule: tay nắm (khi rê chuột), ô màu, chữ, công tắc, nút ×. Không có số hàng khớp.

### 6. Undo

Sửa điều kiện, đổi màu, đổi thứ tự và xoá rule đều vào Undo.

## Risks / Trade-offs

- [Double click để sửa khó phát hiện] → Tooltip trên chữ của rule: "Double-click to edit".
- [Rule của Project hiện ở Log Space không có cột đó] → Hiện mờ kèm lý do, không ẩn, để người dùng không tưởng rule bị mất.
- [Kéo hàng đụng với bấm công tắc] → Chỉ kéo từ tay nắm và phần chữ, không từ công tắc và nút ×.

## Open Questions

- Sửa một rule thành trùng với rule khác có báo không? Đề xuất: cho phép, không báo.
