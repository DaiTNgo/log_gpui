## Context

App là `log_nsh` (log_gpui bỏ qua). Trong `log_nsh/src/saved.rs`, `spaces.json` (`SpacesFile`, `SPACES_VERSION = 1`) giữ một danh sách `rules: Vec<filter_hl::Rule>` dùng chung cho mọi Log Space (Highlight Rule "của Project"); khi chạy, danh sách nằm ở `w.fh.rules`. `filter_hl::Rule` có `id`, `kind`, `text`, `color: u32` (một trong `rule_colors()`), `on`. Mỗi `SpaceEntry` có `view: ViewState` và `part_views` (File View) giữ `filter`, `time_from`, `time_to`, `filter_columns`, nên Filter sống qua lần khởi động. Log Format có `id` ổn định, lưu chung cả app trong `log_formats.json` (`log_nsh/src/formats.rs`, kiểu `LogFormatStore` của `log_core`). Mô hình `Project`/`LogSpace` trong `log_core::workspace` là của log_gpui và không phải đích của change này. MCP đọc và sửa Highlight Rule của Project (`log_nsh/src/mcp/state.rs`, `NOTES.md`: `highlight.add_rule` …). Hai change đang mở chạm cùng vùng: `agent-group-mcp` (Agent Tab, "Apply to my view") và `source-file-log-format` (format của Log Space và của Source File khi Shown Alone).

Quyết định sản phẩm nằm ở ADR-0030 và `CONTEXT.md` (Highlight Template, Highlight Rule, Filter, Agent Tab).

## Goals / Non-Goals

**Goals:**
- Danh sách Highlight Rule hiệu lực của mỗi Log Space và Agent Tab được tính từ một nguồn: Template đang theo hoặc danh sách riêng, cộng trạng thái tắt của riêng nó.
- Template chung cả app, theo format id, có revision để biết "Template đã đổi".
- Chuyển dữ liệu cũ một lần, không mất màu nào.
- Filter và Time Range chỉ sống trong bộ nhớ.

**Non-Goals:**
- Template cho Filter, Search hay cột.
- Đồng bộ Template giữa các máy, export/import Template (ngoài copy/paste rule dạng chữ).
- Gộp ba chiều giữa danh sách riêng và Template; chỉ có xem khác biệt và lấy từng rule.
- Đổi Text Highlight hay Value Color.

## Decisions

### D1. Mô hình Highlight của một Log Space

```
SpaceHighlights {
  source: Following { template: TemplateId }
        | Own { rules: Vec<Rule>, from: Option<(TemplateId, Rev)> },
  off: HashSet<RuleId>,          // tắt là của Log Space
  dismissed: Option<(TemplateId, Rev)>,  // "Bỏ qua"
}
```

- `SpaceHighlights` là một trường mới của `SpaceEntry` (serde default), thay cho `SpacesFile.rules`.
- Danh sách hiệu lực = rule của Template (Following) hoặc `rules` (Own), với `on = !off.contains(id)`. Đây là thứ đặt vào `w.fh.rules` khi tab của Log Space hiện, nên phần tô màu hiện có không đổi.
- `from` ghi Template và revision lúc tách ra; có `from` và Template có revision mới hơn (và khác `dismissed`) thì hiện báo.
- Chép từ Template giữ nguyên `RuleId`, nên `off`, "Xem khác biệt" và việc so "giống hệt" khớp theo id.
- Template không lưu bật/tắt: rule của Template ghi không có `on`, và `on` chỉ còn ý nghĩa trong danh sách hiệu lực đưa cho view.
- Logic thuần (giải danh sách hiệu lực, tách ra, so "giống hệt", khác biệt, đọc/ghi chữ clipboard) nằm trong một module riêng không phụ thuộc UI (`log_nsh/src/hl_template.rs`) để test bằng unit test.

Phương án bỏ: lưu bản chép ngay cả khi đang theo (snapshot). Bỏ vì phải tự đồng bộ mỗi lần Template đổi và dễ lệch.

### D2. Kho Template chung cả app

Kho Template lưu ở `highlight_templates.json` trong `config_dir()`, cạnh `log_formats.json` (`formats.rs`), ghi nguyên tử bằng `log_core::fs_util::write_atomic`, đọc một lần lúc khởi động như kho Log Format:

```
{ formats: { "<format id>" | "auto-detect": {
    default: Option<TemplateId>,
    templates: [ { id, name, rev, rules: [ {id, kind, text, color} ] } ] } } }
```

- Khoá theo format id chứ không theo tên, để đổi tên Log Format không làm mất Template. Xoá một Log Format không built-in xem ở Open Questions.
- `rev` tăng mỗi lần "Lưu vào mẫu"; đổi tên và ★ không tăng `rev`.
- `RuleId` duy nhất cả app (u64 lấy từ bộ đếm của kho) để rule chép qua lại giữa Log Space và Template không đụng nhau.
- `color` của rule lưu dạng chỉ số hue trong `RULE_HUES` (hoặc `#RRGGBB` khi không thuộc bảng), không lưu RGB của một Theme, để Template đúng màu ở cả Theme sáng và tối.

Phương án bỏ: nhét Template vào `LogFormat` hay vào `spaces.json`. Bỏ vì Auto-detect không phải một `LogFormat`, và Template đổi thường hơn format nhiều.

### D3. Khoá format của một Log Space

Một hàm duy nhất `template_key(space) -> FormatKey` (`Format(id)` | `AutoDetect`): Log Space nhiều file dùng Log Space's Log Format; Log Space một file dùng File's Own Log Format; không có thì `AutoDetect`. Source File Shown Alone không có khoá riêng, dùng `SpaceHighlights` của Log Space. Hàm này dựa vào cách giải format của `source-file-log-format`; khi khoá đổi (người dùng đổi format), Log Space đang Following được trỏ sang ★ của khoá mới (hoặc Own trống), Own giữ nguyên và xoá `from`.

### D4. Undo

- Sửa trong Log Space (kể cả tách ra, paste, chọn Template) là một bước Undo của Log Space đó, lưu trạng thái `SpaceHighlights` trước.
- "Lưu vào mẫu" là một bước Undo của Log Space nơi bấm, lưu cả Template trước (rules, rev) lẫn `SpaceHighlights` trước. Undo ghi lại Template cũ với `rev` mới (không lùi rev), để Log Space khác đã "Bỏ qua" vẫn tính đúng.
- Xoá Template trong Settings: toast có Undo, giữ Template đã xoá và danh sách Log Space đã chuyển sang Own để trả lại.

### D5. Làm mới view

View đang tô bằng danh sách hiệu lực. Mọi thay đổi Template phát một sự kiện "template changed (key, id)"; mọi Log Space đang mở có Following tới Template đó, và mọi Agent Tab tương tự, tính lại danh sách hiệu lực và tô lại như khi người dùng sửa rule. Log Space Own có `from` trùng chỉ cập nhật dòng báo.

### D6. Filter không lưu

Trong `ViewState`, `filter`, `time_from`, `time_to` thành `#[serde(skip_serializing)]` (đọc được từ file cũ nhưng bị bỏ khi nạp, không bao giờ ghi), cho cả `view` lẫn `part_views`. `filter_columns` (các cột có hàng trong mục Filter) vẫn được lưu: đó là cách bày mục Filter, không phải điều kiện, và "Clear all" cũng giữ nó. Trong lúc app chạy, `SpaceEntry` vẫn nằm trong `Ws::spaces` khi tab đóng, nên Filter còn nguyên; cần sửa `ViewState::forget_session` (hiện giữ Filter khi tab đóng) cho khớp, và test `a_closed_tab_forgets_its_search_and_focus_tabs_and_keeps_its_filter` vẫn đúng.

### D7. Clipboard dạng chữ

Mỗi rule một dòng: `<màu> <điều kiện>`. Màu là `hue` hoặc `hue-shade` của Highlight Palette (`orange`, `red-strong`) hoặc `#RRGGBB`; token đầu tiên luôn là màu nên điều kiện (Search Expression có khoảng trắng) không gây nhập nhằng. Điều kiện dùng đúng parser của ô New rule. Copy không ghi bật/tắt.

### D8. Agent Tab

Agent Tab giữ `SpaceHighlights` của riêng nó, chép từ Log Space của người dùng lúc mở (cùng `source`, cùng `off`). Các tool `highlight.*` của MCP nhận đích như các tool khác: `agent` (mặc định trong Agent Group) sửa của Agent Tab, `user` sửa của Log Space người dùng và báo trên status bar. Không tool nào nhận Template làm đích. "Apply to my view" chép `SpaceHighlights` của Agent Tab sang Log Space, một bước Undo.

### D9. Tên trên giao diện

Chữ "mẫu" đã dùng cho mẫu Log Format dựng sẵn trong trình sửa Log Format. Giao diện ghi đủ "Mẫu Highlight" ở Settings và ở picker; trong mục Highlights, nơi ngữ cảnh rõ, dùng "mẫu" ngắn.

## Risks / Trade-offs

- [Sửa Template từ một Log Space đổi màu ở mọi Log Space khác đang theo, kể cả ở cửa sổ hay Project khác] → dòng nhắc "Đổi cho N Log Space" cạnh "Lưu vào mẫu", và Undo.
- [Hai change đang mở (`agent-group-mcp`, `source-file-log-format`) chạm cùng code] → làm change này sau khi hai change đó vào main, hoặc tách task Agent Tab sau cùng; `template_key` chỉ phụ thuộc vào hàm giải format.
- [Người dùng quen Filter còn sau khi mở lại] → hành vi mới ghi trong ADR-0030; không có cảnh báo riêng.
- [Kho Template hỏng hay không đọc được] → coi như trống như `LogFormatStore`; Log Space Following tới Template không còn thì chuyển thành Own trống và ghi Template không còn.
- [Template lớn tô lại nhiều Log Space đang mở cùng lúc] → chỉ Log Space đang có tab mở tô lại; Dormant tính lại khi được mở.

## Migration Plan

1. `SPACES_VERSION` lên 2. Khi nạp `spaces.json` bản 1 (sau `take_view_rules`, vốn đã gom rule của view cũ vào `SpacesFile.rules`): nếu `rules` không rỗng, mỗi `SpaceEntry` nhận `Own { rules: bản chép, from: None }`, `off` lấy từ các rule có `on = false`, màu RGB đổi về chỉ số hue; không có `SpaceEntry` nào thì tạo Template tên "Project" dưới Auto-detect (★ chỉ khi Auto-detect chưa có ★).
2. Ghi `spaces.json` bản 2 không có `rules`, nên bước 1 chạy một lần.
3. Filter và Time Range cũ bị bỏ khi nạp.
4. Không có đường lùi tự động: bản cũ của app đọc file bản 2 sẽ không thấy Highlight Rule nào. Chấp nhận được vì đây là app một người dùng; ghi chú trong release.

## Open Questions

- Xoá một Log Format không built-in: Template của nó bị bỏ như xoá Template (Log Space đang theo giữ rule thành Own), hay chuyển sang Auto-detect? Đề xuất: bỏ, như xoá Template, kèm Undo của việc xoá format.
- Tên màu trong clipboard dùng tên `Hue`/`Shade` tiếng Anh hiện có; nếu Highlight Palette đổi tên sau này thì chữ cũ vẫn phải đọc được (giữ bảng tên cũ).
