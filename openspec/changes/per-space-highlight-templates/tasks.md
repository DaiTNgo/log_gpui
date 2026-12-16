## 1. Logic thuần của Template (log_nsh/src/hl_template.rs)

- [x] 1.1 Kiểu `FormatKey` (`Format(id)` | `AutoDetect`), `TemplateId`, `Rev`, `Template { id, name, rev, rules }`, rule của Template không có `on`, màu là chỉ số hue trong `RULE_HUES` hoặc `#RRGGBB`
- [x] 1.2 `SpaceHighlights { source: Following | Own { rules, from }, off, dismissed }` với serde default; `effective(&store) -> Vec<Rule>` đặt `on = !off.contains(id)`, Template không còn thì trả danh sách trống
- [x] 1.3 `edit(&mut self, &store, f)`: Following thì chép rule của Template (giữ `RuleId`) thành `Own { from: Some((id, rev)) }` rồi áp `f`; bật/tắt đi đường riêng chỉ sửa `off`
- [x] 1.4 So "giống hệt" (kind, text, color, thứ tự; bỏ qua `on`) và tự trở lại Following sau mỗi lần sửa
- [x] 1.5 `changed_notice(&store)`: có `from`, Template còn, `rev` mới hơn và khác `dismissed`
- [x] 1.6 `diff(own, template)`: chỉ ở Template, khác màu/điều kiện (khớp theo `RuleId`), chỉ ở Log Space
- [x] 1.7 Đọc/ghi chữ clipboard: `<màu> <điều kiện>` mỗi dòng, màu `hue`/`hue-shade`/`#RRGGBB`, điều kiện qua parser của ô New rule; paste trả rule đọc được, số dòng bỏ, và gộp điều kiện trùng (đổi màu)
- [x] 1.8 Unit test cho 1.2–1.7: theo/tách/giống hệt, tắt không tách, báo đổi và Bỏ qua, diff, clipboard (dòng hỏng, trùng, Search Expression có khoảng trắng)

## 2. Kho Template chung cả app

- [x] 2.1 `HighlightTemplateStore` (formats → { default, templates }, bộ đếm `RuleId`), đọc/ghi `highlight_templates.json` trong `config_dir()` cạnh `log_formats.json`, ghi nguyên tử; file hỏng coi như trống
- [x] 2.2 Thao tác: tạo (Template đầu tiên của format thành ★), lưu vào (tăng `rev`), đổi tên (từ chối trùng trong format), đặt/bỏ ★, xoá (trả các Log Space đang theo để chuyển Own)
- [x] 2.3 Phát sự kiện "template changed (key, id)" để các tab đang mở tính lại danh sách hiệu lực và dòng báo
- [x] 2.4 Unit test kho: ★ đầu tiên, tên trùng, xoá, `rev`, đọc file hỏng

## 3. Lưu Highlight theo Log Space, Filter không lưu (saved.rs)

- [x] 3.1 `SpaceEntry.highlights: SpaceHighlights` (serde default); bỏ việc ghi `SpacesFile.rules`
- [x] 3.2 `SPACES_VERSION = 2`; nạp bản 1: sau `take_view_rules`, chép `rules` vào mọi `SpaceEntry` thành `Own` (off từ `on = false`, màu RGB → chỉ số hue), không có Log Space thì tạo Template "Project" dưới Auto-detect; ghi lại bản 2
- [x] 3.3 `ViewState`: `filter`, `time_from`, `time_to` thành `skip_serializing` cho `view` và `part_views`; giữ `filter_columns`; kiểm `forget_session` vẫn giữ Filter khi tab đóng trong phiên
- [x] 3.4 Sửa test `highlight_rules_are_the_projects_and_older_files_move_theirs_there` thành test chuyển dữ liệu mới; thêm test Filter không còn sau khi nạp lại và còn khi đóng tab trong phiên

## 4. Danh sách hiệu lực trong view (filter_hl.rs, view_cmds.rs)

- [x] 4.1 `w.fh.rules` lấy từ `SpaceHighlights::effective` của Log Space của tab đang hiện; File View và Source File Shown Alone dùng của Log Space
- [x] 4.2 Mọi thao tác hiện có (thêm, sửa tại chỗ, đổi màu, kéo thứ tự, xoá, "Highlight rows where…") đi qua `SpaceHighlights::edit`; bật/tắt chỉ sửa `off`; mỗi việc một bước Undo của Log Space
- [x] 4.3 Nhận sự kiện Template đổi: Log Space đang mở theo Template đó tô lại; Dormant tính lại khi mở
- [x] 4.4 Đổi format của Log Space: tính lại `FormatKey`; Following chuyển sang ★ của khoá mới (không có thì Own trống), Own giữ và xoá `from`

## 5. Mục Highlights (right_dock.rs)

- [x] 5.1 Tiêu đề có picker: Template của `FormatKey` (★, ✓), "Chỉ Log Space này", "Lưu thành mẫu mới…", "Quản lý mẫu của ‹format›…" mở Settings ▸ Log Formats ở format đó; chọn Template Undo được
- [x] 5.2 Tiêu đề ghi tên Template, kèm ● khi Own có `from`; ghi "‹tên› đã bị xoá" khi Template của `from` không còn
- [x] 5.3 Khi ●: "Về lại mẫu", "Lưu vào mẫu" (kèm "Đổi cho N Log Space"), "Lưu thành mẫu mới"; hộp tên gợi ý "‹tên› 2"; Undo "Lưu vào mẫu" trả Template cũ với `rev` mới
- [x] 5.4 Dòng báo Template đã đổi với "Xem khác biệt", "Lấy bản mẫu", "Bỏ qua"; chấm trên tiêu đề khi mục thu gọn; không đánh dấu dòng sidebar
- [x] 5.5 Khung "Xem khác biệt" với "Thêm"/"Lấy" từng rule, mỗi việc Undo được
- [x] 5.6 Menu chuột phải: "Copy" trên rule/các rule đang chọn; "Copy tất cả", "Paste", "Paste thay thế toàn bộ" trên mục; ghi số dòng bị bỏ khi paste

## 6. Settings ▸ Log Formats

- [x] 6.1 Thêm mục Auto-detect (không sửa được) chỉ để giữ Template
- [x] 6.2 Phần Highlight Templates của mỗi mục: tên, ★, số rule, số Log Space đang theo, mở ra xem rule (chỉ đọc), ghi chú rule đổi từ một Log Space; format chưa có Template ghi cách tạo
- [x] 6.3 Đổi tên (báo trùng), đặt/bỏ ★, xoá với toast Undo (Undo trả Template và cho các Log Space theo lại)
- [x] 6.4 Ghi đủ "Mẫu Highlight" trong Settings và picker để không lẫn với mẫu Log Format dựng sẵn

## 7. Agent Tab và MCP

- [x] 7.1 Agent Tab giữ `SpaceHighlights` riêng, chép từ Log Space của người dùng lúc mở (cùng `source`, `off`)
- [x] 7.2 `highlight.add_rule` / `edit_rule` / `remove_rule` sửa danh sách của tab đích (`agent` hay `user`), `user` báo trên status bar với Undo; không tool nào sửa Template
- [x] 7.3 "Apply to my view" chép cả `SpaceHighlights` của Agent Tab, cùng một bước Undo với Filter, Search, cột
- [x] 7.4 `get_state`: `highlight_rules` theo đích (danh sách hiệu lực, Template đang theo, ●); include `log_formats` có tên Template và ★ của mỗi format; cập nhật `mcp/NOTES.md`
- [x] 7.5 Cập nhật requirement "Apply to my view" và "Agent Tab là view riêng" trong change `agent-group-mcp` (hoặc spec `agent-group` nếu đã archive) cho khớp

## 8. Kiểm tra

- [x] 8.1 Chạy test của các module đã sửa (`hl_template`, kho Template, `saved`) bằng `cargo test` theo tên test, không build cả workspace
- [ ] 8.2 Smoke GUI: hai Log Space logcat theo cùng Template, sửa một bên thành ●, Lưu vào mẫu, thấy bên kia đổi; Bỏ qua qua khởi động; Filter trống sau khi mở lại app
