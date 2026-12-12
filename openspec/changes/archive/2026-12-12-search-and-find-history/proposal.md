## Why

Người đọc log dùng đi dùng lại một số điều kiện tìm (mã lỗi, tên service, request id). Hiện mỗi lần phải gõ lại, và theo change `shared-search-focus-group` thì Search và Focus Find không còn được nhớ qua lần mở lại, nên cần một cách lấy lại điều kiện cũ nhanh.

## What Changes

- **History cho ô Search** ở view bar của Main View.
- **History cho ô Focus Find** ở Bottom View, là một danh sách riêng.
- Mỗi ô có **một icon history**; bấm vào mở danh sách các mục gần nhất, bấm một mục thì đưa nó vào ô và chạy. Danh sách không tự mở khi bấm vào ô hay khi gõ.
- Mỗi mục giữ **text và trạng thái công tắc Regex** lúc dùng.
- Lưu **20 mục gần nhất** cho mỗi danh sách; dùng lại một mục thì đưa nó lên đầu, không thêm bản trùng.
- Một mục được ghi khi người dùng nhấn Enter trong ô, hoặc rời ô khi nội dung khác rỗng và hợp lệ.
- History là **của cả app**: dùng chung cho mọi Log Space và mọi Focus Tab, giữ qua lần mở lại app.
- Xoá: nút × ở từng mục và "Clear history" ở cuối danh sách.

**Ngoài phạm vi:**
- History cho ô Go to time, ô Filter Custom Value, Terminal.
- Lưu Search thành mục có tên (saved search), ghim mục, đồng bộ giữa máy.
- Gợi ý khi đang gõ (autocomplete).

## Capabilities

### New Capabilities

- `search-history`: history của ô Search và của ô Focus Find, cách ghi, mở, dùng lại, xoá và nơi lưu.

### Modified Capabilities

(không có)

## Impact

- `crates/log_nsh/src/view_bar.rs`: icon history trong ô Search và danh sách.
- `crates/log_nsh/src/focus_pane.rs` / `bottom.rs`: icon history trong thanh Focus Find.
- Module mới (ví dụ `crates/log_nsh/src/history.rs`): hai danh sách, đọc và ghi file trong thư mục config (cạnh `bottom_view.tsv`).
- `crates/log_nsh/src/search.rs`: điểm ghi mục khi Enter hoặc rời ô.
- `crates/log_nsh/tests/`: test mới.
- `CONTEXT.md`: thuật ngữ **Search History**.
