## Why

Menu chuột phải trên dòng log đang làm nhiều việc đã có chỗ khác: mở Log Format (menu Log Space và status bar đã có), tạo điều kiện Filter và Highlight Rule (right dock đã có). Spec còn mô tả một kiểu chọn text từ giữa dòng này tới giữa dòng khác mà `log_nsh` không có và không thao tác nào cần. Change này thu menu về đúng ba trạng thái dễ đoán và chỉ giữ hai kiểu chọn.

## What Changes

- **Ba trạng thái khi chuột phải**, mỗi trạng thái một menu:
  - Chưa chọn gì: Copy line, Bookmark, Add to Bookmark ▸ (trên dòng dưới con trỏ).
  - Text trong một ô: Copy, Mark here, Highlight everywhere, Color…, và gỡ Marker / Text Highlight khi con trỏ ở trên nó.
  - Nhiều dòng (Line Selection): Copy N lines, Bookmark, Add to Bookmark ▸.
- **Bỏ "Log Format…"** khỏi menu dòng ở mọi trạng thái. **BREAKING**
- **Bỏ "Show only", "Hide" và "Highlight rows where…"** khỏi Selection Menu, kể cả dạng "chuột phải lên ô không có vùng chọn". Lọc và Highlight Rule chỉ tạo từ right dock. **BREAKING**
- **"Add to Bookmark" thành menu con** thay cho mỗi Bookmark một mục ở cấp trên.
- **Chỉ có hai kiểu chọn**: nguyên dòng ở Gutter, và text trong một ô của một dòng. Bỏ yêu cầu chọn text qua nhiều ô và nhiều hàng. **BREAKING** (với spec; `log_nsh` chưa từng có).
- **Bôi được text ở mọi ô** (TIMESTAMP, SOURCE, LEVEL, MODULE, Detected Field), không chỉ MESSAGE; Marker và Text Highlight dùng được ở đó.
- Chuột phải lên một dòng ngoài Line Selection thay vùng chọn bằng dòng đó; không có Undo cho việc này.

**Ngoài phạm vi:**
- Δt ở status bar và dải Time trong Inspector: change `line-time-deltas`.
- "Search for this", "Add to Search", Time Range từ dòng: đã cân nhắc và loại.
- Phím M, H, B, ⇧B: không đổi.

## Capabilities

### New Capabilities

(không có)

### Modified Capabilities

- `selection-menu`: Selection Menu chỉ mở trên vùng chọn text trong một ô và chỉ còn Copy, nhóm màu, nhóm gỡ màu; bỏ hai requirement lọc và Highlight Rule; Line Menu mở cả khi chưa chọn gì, có menu con Add to Bookmark, không có Log Format….
- `parsed-view-fidelity`: thay requirement chọn text qua nhiều ô và nhiều hàng bằng chọn text trong một ô; ⌘C chép text đã bôi hoặc các dòng của Line Selection.
- `highlight-rule`: bỏ requirement "Tạo nhanh từ ô".
- `log-filter`: requirement "Không còn các điểm vào cũ" bỏ câu cho lọc từ Selection Menu.

## Impact

- `crates/log_nsh/src/marks.rs`: `lines_menu` (bỏ Log Format…, menu con), `text_menu` (bỏ ba mục), `rows_where` và `RowsWhere` (xoá nếu không còn nơi gọi), `text_selected`.
- `crates/log_nsh/src/grid.rs`, `crates/log_nsh/src/focus_pane.rs`: mọi ô đều `selectable` và báo vùng chọn theo vị trí của ô trong dòng lưu.
- `crates/log_nsh/src/inspector.rs`: vùng chọn qua nhiều dòng chỉ có Copy.
- `crates/log_nsh/tests/` (`bookmarks.rs`, `focus_pane.rs`, `filter_highlights.rs`) và `crates/log_core/tests/ui_model_view_selection_menu.rs` nếu còn dùng chung mô hình menu.
- `CONTEXT.md`: Selection Menu, Line Menu, Line Selection, Marker.
