## Context

- `inspector.rs`: `body(w)` vẽ dải Time rồi text của dòng hiện tại; `where_text`, `path_text` cho header. Text bôi được, có menu Selection Menu; vùng chọn có xuống dòng thì menu chỉ còn Copy (`line-and-text-menus`).
- Spec `inspector`: "Inspector SHALL hiện text lưu trữ của dòng đang xem, kèm mọi Continuation Line của nó, đúng từng ký tự"; "Bấm lên một Continuation Line SHALL hiện Parent Line của nó"; không có nút Copy.
- Marker và Text Highlight tính theo byte của text lưu trữ của một dòng.
- `serde_json` đã có trong workspace (kiểm tra `Cargo.toml` của `log_nsh` khi làm).

## Goals / Non-Goals

**Goals:**

- Biết ngay mình đang đứng ở dòng nào của một stack trace.
- Đọc được payload JSON mà không rời app.
- Không bao giờ làm sai thứ được chép ra.

**Non-Goals:**

- Không sửa hay sắp lại nội dung JSON (không đổi thứ tự khoá, không đổi số, không bỏ escape).
- Không phải trình xem JSON có gập mở.

## Decisions

### 1. Tô dòng hiện tại

Khối luôn là Parent Line và mọi Continuation Line của nó. Hàng ứng với dòng hiện tại (dòng người dùng đã bấm hoặc tới bằng phím) có nền `HOVER` nhẹ và số dòng đậm hơn. Khi khối chỉ có một dòng thì không tô. Khi dòng hiện tại đổi trong cùng một khối, Inspector không cuộn về đầu mà cuộn vừa đủ để hàng được tô nằm trong tầm nhìn.

### 2. Công tắc Pretty

Một công tắc chữ "Pretty" ở header, trước icon chỗ đặt. Trạng thái là một giá trị lưu cho cả app (cùng nơi các tuỳ chọn giao diện khác), mặc định tắt. Có lệnh "Inspector: Toggle Pretty" trong Command Palette và Keymap, không gán Shortcut. Công tắc luôn hiện, kể cả khi dòng không có JSON (để vị trí header không nhảy); khi đó nó không đổi gì.

### 3. Tìm đoạn JSON

Với mỗi dòng của khối: tìm ký tự `{` hoặc `[` đầu tiên mà từ đó tới một `}` / `]` cân bằng là JSON hợp lệ (thử lần lượt các vị trí mở, tối đa 8 vị trí đầu). Đoạn hợp lệ phải là object hoặc array có ít nhất một phần tử. Mỗi dòng trình bày nhiều nhất một đoạn (đoạn đầu tiên hợp lệ). Dòng dài hơn 256 KB không được trình bày.

### 4. Trình bày

Phần trước đoạn JSON giữ nguyên trên hàng đầu; đoạn JSON được vẽ thụt lề 2 dấu cách, mỗi khoá hoặc phần tử một hàng; phần sau đoạn JSON nối vào hàng cuối. Thứ tự khoá, dạng số, chuỗi và escape giữ nguyên như trong file: chỉ chèn xuống dòng và thụt lề ở chỗ khoảng trắng JSON được phép. Object hay array rỗng giữ trên một hàng. Syntax Color áp cho khoá, chuỗi, số như view.

Các hàng thêm ra không có số dòng (số dòng chỉ ghi ở hàng đầu của mỗi dòng lưu).

### 5. Chép và đánh dấu khi Pretty bật

- Chọn hết rồi chép: clipboard là text lưu trữ của khối, giống hệt khi Pretty tắt.
- Chép một vùng chọn nằm trong phần đã trình bày: clipboard là các ký tự của dòng lưu từ điểm đầu tới điểm cuối của vùng chọn (ánh xạ ngược về byte gốc), không có xuống dòng và thụt lề do Pretty chèn.
- Marker và Text Highlight đã có vẫn được tô đúng chỗ trong phần đã trình bày (ánh xạ byte gốc sang vị trí hiển thị). Tạo Marker mới trên vùng chọn trong phần đã trình bày được phép khi vùng chọn ứng với một đoạn liền của dòng lưu, tức là luôn được; vùng chọn trải qua nhiều dòng lưu vẫn chỉ có Copy.

Cần một bảng ánh xạ vị trí hiển thị ↔ byte gốc cho mỗi dòng đã trình bày; module `pretty` trả về bảng đó cùng các hàng.

## Risks / Trade-offs

- [Ánh xạ vùng chọn sai làm chép sai] → Unit test khứ hồi: với mọi vùng chọn trên phần đã trình bày, text chép ra là một đoạn con của dòng lưu. Chọn hết luôn so với text lưu trữ.
- [Đoạn `{...}` không phải JSON (ví dụ `{user}`) bị nhận nhầm] → Chỉ trình bày khi parse được trọn đoạn cân bằng.
- [JSON rất lớn làm chậm] → Giới hạn 256 KB mỗi dòng; trình bày chạy ngoài luồng vẽ nếu đo thấy chậm.
- [Người dùng bật Pretty rồi quên, tưởng log thật có xuống dòng] → Công tắc ở header luôn cho thấy trạng thái; các hàng thêm ra không có số dòng.

## Open Questions

- JSON nằm trong chuỗi đã escape (`"payload":"{\"a\":1}"`) có nên trình bày lồng không? Đề xuất: không ở bản này.
