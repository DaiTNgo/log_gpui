## Context

- `CONTEXT.md`: Log Format "is chosen for a Log Space or a Source File, or applies on its own by a file name glob". Quy tắc 39: dòng không khớp vẫn là một hàng, giữ text trong MESSAGE, chỉ để trống ô không đọc được. Quy tắc 22: gộp theo timestamp; file không có timestamp nào xếp sau mọi dòng khác.
- `log_nsh`: `Cols { source, level, module }` là các công tắc cố định; mục Columns liệt kê TIMESTAMP, SOURCE, LEVEL, MODULE, MESSAGE rồi nhóm Detected. `grid.rs` cũng vẽ "cột từ Log Format". Setting `sourceCol` ("Source Column", mặc định bật).
- Menu (`actions.rs`): "Log Format…" có trên `Target::File` và trên `Target::Space` khi Log Space có một file.
- `hide-columns-in-main-view` (đã làm) quy định: thứ tự "cột cố định, cột từ Log Format, rồi Detected Field"; Log Space mới bật LEVEL, MODULE.

Người dùng đã chốt: cột theo đúng Log Format; mặc định không tắt cột nào; Log Space nhiều file theo Log Format của Log Space cho toàn bộ file; dòng file vẫn giữ "Log Format…" cho trường hợp mở riêng file đó.

## Goals / Non-Goals

**Goals:**

- Một quy tắc để biết Log Format nào đang áp: nhiều file thì của Log Space, một file thì của file.
- Bộ cột thấy trên màn hình đúng là bộ cột của format đó.

**Non-Goals:**

- Không ánh xạ cột giữa các format khác nhau trong cùng Log Space.
- Không cho từng file trong Log Space nhiều file dùng format riêng khi hiển thị.

## Decisions

### 1. Format đang áp

```
Log Space một file   → Log Format của file (đã chọn, hoặc theo glob, hoặc tự nhận)
Log Space nhiều file → Log Format của Log Space
```

Format của Log Space là một giá trị lưu cùng Log Space. Format riêng của file vẫn lưu cùng file và không bị đổi khi file nằm trong Log Space nhiều file.

Cân nhắc khác (tôi đã đề xuất): mỗi file tách bằng format riêng rồi xếp giá trị vào cột của Log Space theo tên. Người dùng chọn cách một format tách mọi dòng: đơn giản để giải thích, và người dùng chủ động chọn format chung. Cái giá: file có format quá khác sẽ có dòng không khớp (xem mục 4).

### 2. Giá trị ban đầu và chuyển trạng thái

- Tạo Log Space từ nhiều file: format của Log Space = format đang áp của file đầu tiên.
- "Add files…" vào Log Space một file: format của Log Space = format của file đang có; cột trên màn hình không nhảy.
- Thêm file vào Log Space đã có nhiều file: format của Log Space không đổi.
- Bỏ file tới khi còn một file: Log Space dùng format riêng của file còn lại; format của Log Space vẫn được giữ, và dùng lại nếu Log Space lại có từ hai file.
- Live Log Space theo cùng quy tắc theo số file nó theo dõi.

### 3. Nơi đặt

| Dòng trong sidebar | "Log Format…" mở trình soạn cho |
|---|---|
| Log Space một file | Format của file |
| Log Space nhiều file | Format của Log Space |
| File trong Log Space nhiều file | Format riêng của file |

Trình soạn mở từ dòng file của Log Space nhiều file ghi một dòng ở đầu: "Used when this file is opened on its own. <tên Log Space> uses its own Log Format." kèm liên kết mở format của Log Space. Preview của nó dùng dòng của chính file đó.

Chip Log Format ở status bar hiện format đang áp của Log Space đang xem, và bấm mở format đó.

### 4. File có format khác

Không có xử lý riêng; hai quy tắc có sẵn áp dụng: dòng không khớp giữ text trong MESSAGE với các ô khác trống, và file không đọc được timestamp nào xếp sau mọi dòng khác. Để người dùng nhận ra, dòng file trong sidebar có dấu cảnh báo nhỏ khi hơn một nửa số dòng đã đọc của file không khớp format của Log Space; tooltip: "Most lines of this file do not match the Log Space's Log Format".

### 5. Bộ cột theo format

`Cols` thành danh sách công tắc theo tên cột của format đang áp (thay các field cố định). Thứ tự vẽ: đúng thứ tự cột trong format; SOURCE chèn ngay sau TIMESTAMP khi Log Space có từ hai file và Setting "Source Column" bật; các Detected Field đang bật đứng sau cùng, trước MESSAGE nếu MESSAGE là cột cuối của format (giữ MESSAGE co giãn ở cuối như hiện nay).

Mục Columns liệt kê cùng thứ tự đó, dùng tên cột như format đặt. TIMESTAMP và MESSAGE vẫn không có công tắc. Format không có cột level thì không có dòng LEVEL.

### 6. Mặc định và dữ liệu đã lưu

Log Space mới: mọi cột của format bật; SOURCE theo Setting (mặc định bật) khi có từ hai file; Detected tắt. Log Space đã có bộ cột lưu từ trước giữ nguyên lựa chọn của nó; cột của format chưa có trong dữ liệu lưu được coi là bật.

Khi format đang áp đổi (đổi format của Log Space, hoặc chuyển giữa một file và nhiều file): công tắc được giữ theo tên cột; cột mới bật; công tắc của cột không còn thì bỏ. Điều kiện Filter và Highlight Rule trên cột không còn trong format không khớp dòng nào và hiện mờ trong mục của chúng; không tự xoá.

### 7. Show all

Dòng đầu mục Columns có "Show all" khi có ít nhất một cột của format (hoặc SOURCE) đang tắt. Bấm bật lại các cột đó, không đụng Detected Field. Có Undo.

## Risks / Trade-offs

- [File format khác dồn xuống cuối Log Space] → Dấu cảnh báo trên dòng file; lối ra là đổi format của Log Space hoặc "Open in new Log Space".
- [Đổi format trên dòng file mà không thấy gì đổi trong Log Space] → Dòng ghi chú ở đầu trình soạn.
- [Đổi format của Log Space phải tách lại mọi file] → Dùng lại đường Indexing có tiến độ và dừng được.
- [Log Space cũ đổi cách đọc sau khi nâng cấp] → Log Space nhiều file đã có nhận format của file đầu tiên, như Log Space mới.
- [Sửa `column-visibility` trước khi change gốc được archive] → Ghi thứ tự archive trong proposal.

## Open Questions

- Ngưỡng "hơn một nửa không khớp" cho dấu cảnh báo có phù hợp không, hay cảnh báo ngay khi file không đọc được timestamp nào?
