## Why

Khi dòng hiện tại là một dòng giữa stack trace, Inspector hiện cả khối nhưng không cho biết dòng nào là dòng vừa bấm. Và log hay mang một đoạn JSON dài trên một dòng: Inspector tự xuống dòng nhưng vẫn là một khối chữ liền, khó tìm một khoá.

## What Changes

- **Tô dòng hiện tại trong khối**: Inspector tiếp tục hiện từ Parent Line tới Continuation Line cuối; dòng đang là dòng hiện tại có nền nhẹ.
- **Công tắc Pretty** ở header của Inspector: khi bật, đoạn JSON hợp lệ trong dòng được trình bày thụt lề, mỗi khoá một dòng.
  - Chỉ đổi cách hiển thị: chép cả Inspector vẫn ra đúng text lưu trữ.
  - Mặc định tắt; trạng thái nhớ cho cả app.
  - Dòng không có JSON hợp lệ thì hiển thị như cũ.

**Ngoài phạm vi:**
- Bảng khoá / giá trị của các cột; gập mở từng nhánh JSON; định dạng XML hay key=value.
- Nút Copy, nút tới dòng kế tiếp, nút Copy path trong Inspector.
- Dải Time: đã có từ `line-time-deltas`.
- Chỗ đặt Inspector: `bottom-view-placement`.

## Capabilities

### New Capabilities

(không có)

### Modified Capabilities

- `inspector`: requirement "Inspector luôn hiện đủ text" thêm việc tô dòng hiện tại và ngoại lệ hiển thị khi Pretty bật; thêm requirement mới cho công tắc Pretty.

## Impact

- `crates/log_nsh/src/inspector.rs`: tô dòng hiện tại, công tắc Pretty ở header, vẽ JSON đã trình bày.
- Module mới nhỏ (ví dụ `crates/log_nsh/src/pretty.rs`): tìm đoạn JSON trong một dòng và dựng các hàng hiển thị, có unit test.
- `crates/log_nsh/src/prefs.rs`: lưu trạng thái Pretty.
- `crates/log_nsh/src/marks.rs`: Marker và Text Highlight khi vùng chọn nằm trong phần đã trình bày.
- `crates/log_nsh/tests/inspector.rs`.
- `CONTEXT.md`: Inspector.
- Độc lập với các change khác của Bottom View.
