## Context

- `focus_pane.rs`: thanh Find có ô "Find in Focus Tab", công tắc Regex, phễu Find Filter, bút Search Highlight (`pen`), số "n of N" khi đang Find, nút ↑ ↓. `more_menu` có "Export lines…" và "Open in new tab" (`w.open_lines_in_tab(&rows, "focus")`).
- `fp.listed` là các dòng qua Filter và Search; `fp.shown` là các dòng tab đang vẽ (sau Find Filter); `fp.hits` là chỗ Find tìm thấy.
- Keymap: ⌘F là `search.find` ("Search: Find in Log"), ⌘W là `tabs.close`, ⌘⇧F là Filter. Có `focus_pane.toggle_find_filter` không gán phím.
- Settings › Log view đã có mục Search Highlight.
- Không thấy code bám dòng mới trong `focus_pane.rs`.

## Goals / Non-Goals

**Goals:**

- Nhìn hàng tab là biết tab nào đang bị Find Filter thu hẹp.
- Thanh Find chỉ chứa thứ thuộc về Find.
- Luôn biết tab đang liệt kê bao nhiêu dòng và vì sao trống.

**Non-Goals:**

- Không đổi cách Find, Find Filter hay Search tính kết quả.
- Không thêm phím đóng tab.

## Decisions

### 1. Dấu phễu trên tên tab

Tên tab là "Focus" hoặc "Focus N" (theo `shared-search-focus-group`), thêm glyph phễu nhỏ sau tên khi `find_filter` của tab bật và ô Find của nó khác rỗng. Phễu bật mà Find rỗng thì không thu hẹp gì, nên không vẽ dấu. Tooltip: "Find Filter is on".

### 2. ⌘F theo ngữ cảnh

Thêm lệnh `focus_pane.find` ("Focus Find: Focus the Find Field"). ⌘F được gán cho cả hai lệnh, phân biệt bằng ngữ cảnh con trỏ: khi con trỏ bàn phím ở trong Bottom View (danh sách dòng của Focus Tab hoặc thanh Find) thì chạy `focus_pane.find`; ngoài ra chạy `search.find`. Nhấn ⌘F khi đã ở ô Find thì chọn hết nội dung ô.

Cân nhắc khác: một phím riêng (⌘⇧F đã dùng cho Filter). Loại: người dùng quen ⌘F là "tìm ở chỗ tôi đang đứng".

### 3. Bỏ bút

Xoá nút bút và `pen` khỏi thanh Find. Trạng thái Search Highlight vẫn là Setting của cả app, chỉ đổi ở Settings › Log view. Lệnh trong Command Palette (nếu có) giữ lại.

### 4. Số dòng

Một chỗ ghi ở cuối thanh Find, trước ↑ ↓:

| Trạng thái | Ghi |
|---|---|
| Ô Find rỗng | "1 204 lines" (`shown.len()`) |
| Có Find, phễu tắt | "3 of 41" (vị trí / số chỗ tìm thấy) |
| Có Find, phễu bật | "41 of 1 204 lines" (`shown.len()` / `listed.len()`) |

Số dùng dấu cách ngăn nghìn như chỗ khác trong app. Một dòng thì ghi "1 line". Khi phễu bật, ↑ ↓ vẫn đi giữa các dòng.

### 5. Bám dòng mới ở Live

Khi `listed` dài thêm: nếu trước đó danh sách đang cuộn tới cuối (hàng cuối nằm trong tầm nhìn) thì cuộn tới cuối mới; nếu không thì giữ vị trí. Độc lập với Follow của Main View và với Pause (Pause thì không có dòng mới). Không đổi dòng hiện tại. Mỗi Focus Tab tự giữ trạng thái này.

### 6. Trạng thái rỗng

| Điều kiện | Câu |
|---|---|
| Search rỗng và Filter không có điều kiện | "Search above or add a Filter to list lines here" |
| Có điều kiện, `listed` rỗng | "No line passes the Filter and Search" |
| `listed` khác rỗng, phễu bật, `shown` rỗng | "Find matches none of the N lines" + nút "Turn off Find Filter" |

### 7. Hành động trên cả tab

- Xoá `more_menu` và nút ⋯ của Focus.
- Menu chuột phải của tab: Duplicate tab, Close tab, Bookmark all lines, Export lines…, rồi các mục chỗ đặt.
- Nút Copy (⇧⌘C) giữ nguyên.
- Nút × trên tab khi rê chuột, chỉ khi nhóm có từ hai tab. ⌘W vẫn đóng tab Log Space.

## Risks / Trade-offs

- [⌘F hai nghĩa gây bất ngờ] → Ngữ cảnh rõ: con trỏ ở dưới thì tìm ở dưới. Command Palette có cả hai lệnh với tên khác nhau.
- [Người quen bấm bút để tắt tô Search] → Còn ở Settings; ghi trong ghi chú phát hành.
- [Bỏ "Open in new tab" mất cách giữ bản chụp các dòng] → Bookmark all lines và Export lines… thay thế.

## Open Questions

- Lệnh "Search Highlight" có cần Shortcut mặc định sau khi bỏ bút không? Đề xuất: không.
