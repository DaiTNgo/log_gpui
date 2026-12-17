## ADDED Requirements

### Requirement: Saved Filter thuộc một Log Format
Saved Filter SHALL là một bộ điều kiện Filter có tên, thuộc một Log Format, hoặc thuộc Auto-detect khi các dòng không có Log Format, giống Highlight Template. Một Saved Filter SHALL giữ, cho mỗi cột có điều kiện:
- các Filter Value có Value State Show hoặc Hide, kèm dạng hiển thị của chúng;
- các Custom Value kèm Value State.

Saved Filter SHALL NOT giữ Time Range, trạng thái tạm tắt, hay các cột đã thêm vào mục Filter mà chưa có điều kiện. Tên SHALL là duy nhất trong một Log Format, không phân biệt hoa thường. Mọi Saved Filter của app SHALL được lưu trong `saved_filters.json` ở thư mục cấu hình, cạnh `highlight_templates.json`, và SHALL còn sau khi khởi động lại app. Mọi cửa sổ và mọi Log Space SHALL dùng chung tệp đó.

#### Scenario: Thuộc Log Format
- **WHEN** người dùng lưu "Quiet system" trong một Log Space có Log Format "Android logcat"
- **THEN** "Quiet system" có trong danh sách Saved Filter của mọi Log Space và File View có Log Format "Android logcat", và không có ở Log Space dùng Log Format khác

#### Scenario: Không giữ Time Range
- **WHEN** Filter có `tag` = `chatty` ở Hide và Time Range từ 10:00 tới 10:05, và người dùng lưu nó thành "Quiet system"
- **THEN** "Quiet system" chỉ giữ `tag` = `chatty` ở Hide

#### Scenario: Còn sau khởi động lại
- **WHEN** người dùng lưu "Quiet system", thoát app rồi mở lại
- **THEN** "Quiet system" vẫn có trong danh sách

### Requirement: Menu Saved Filters ở đầu mục Filter
Dòng đầu của mục Filter SHALL có nút "Saved". Bấm nút SHALL mở một menu gồm:
- các Saved Filter của Log Format của view, sắp theo tên; mục đang khớp đúng Filter hiện tại có dấu ✓;
- "Save as…", tắt khi Filter không có điều kiện nào;
- menu con "Delete", liệt kê các Saved Filter; không hiện khi chưa có Saved Filter nào.

Khi Log Format chưa có Saved Filter nào, menu SHALL ghi "No saved filters for <Log Format>". Lệnh "Filter: Apply Saved Filter…" và "Filter: Save as…" SHALL có trong Command Palette.

#### Scenario: Mở menu
- **WHEN** Log Format "Android logcat" có "Quiet system" và "Only my app", và người dùng bấm "Saved"
- **THEN** menu liệt kê "Only my app", "Quiet system", "Save as…" và "Delete"

#### Scenario: Chưa có gì
- **WHEN** Log Format chưa có Saved Filter nào và Filter rỗng
- **THEN** menu ghi "No saved filters for Android logcat", và "Save as…" bị tắt

### Requirement: Lưu Filter hiện tại
"Save as…" SHALL mở một ô tên ngay trong mục Filter, có sẵn tên của Saved Filter đang khớp (nếu có). Enter SHALL lưu, Esc SHALL huỷ. Tên rỗng SHALL NOT được lưu. Khi tên trùng một Saved Filter cùng Log Format, việc lưu SHALL thay thế nó, không hỏi xác nhận; thông báo SHALL ghi "Replaced “<tên>”", và Undo SHALL đưa bản cũ về.

#### Scenario: Lưu mới
- **WHEN** Filter có `tag` = `chatty` và `ActivityManager` ở Hide, người dùng chọn "Save as…", gõ "Quiet system" rồi nhấn Enter
- **THEN** "Quiet system" có trong menu, và thông báo ghi "Saved “Quiet system”"

#### Scenario: Thay thế
- **WHEN** "Quiet system" đã có, và người dùng lưu Filter hiện tại với tên "quiet system"
- **THEN** chỉ còn một "Quiet system", giữ các điều kiện mới, và ⌘Z đưa điều kiện cũ về

### Requirement: Áp dụng một Saved Filter
Chọn một Saved Filter trong menu SHALL thay mọi điều kiện cột của Filter bằng điều kiện của nó, và SHALL giữ nguyên Time Range. Các cột có điều kiện SHALL được thêm vào mục Filter. Một giá trị không có trong view SHALL vẫn được giữ và hiện trong cột với Value State của nó, vì một Live Log Space có thể nhận giá trị đó sau. Điều kiện trên một cột không có trong view SHALL bị bỏ, và thông báo SHALL nói rõ, ví dụ "1 condition left out: column `uid` is not in this view". Áp dụng SHALL tắt trạng thái tạm tắt, và Undo SHALL đưa Filter về như trước.

Một Saved Filter SHALL NOT tự áp dụng: Log Space và File View vẫn mở với Filter rỗng sau khi khởi động lại. Khi điều kiện cột của Filter khớp đúng một Saved Filter, tóm tắt ở dòng đầu mục Filter SHALL ghi tên đó. Khi một điều kiện đổi, tên SHALL biến mất.

#### Scenario: Áp dụng
- **WHEN** Filter có `level` = `DEBUG` ở Hide, và người dùng chọn "Quiet system"
- **THEN** Filter chỉ có các điều kiện của "Quiet system", `level` không còn điều kiện, và dòng đầu mục Filter ghi "Quiet system"

#### Scenario: Giữ Time Range
- **WHEN** Time Range là 10:00 tới 10:05 và người dùng áp dụng "Quiet system"
- **THEN** Time Range vẫn là 10:00 tới 10:05

#### Scenario: Cột không có
- **WHEN** "Only my app" có `uid` = `10234` ở Show, và view không có cột `uid`
- **THEN** điều kiện đó bị bỏ, các điều kiện khác được áp dụng, và thông báo nói `uid` không có trong view

#### Scenario: Undo
- **WHEN** người dùng vừa áp dụng "Quiet system" rồi nhấn ⌘Z
- **THEN** Filter trở lại như trước khi áp dụng

#### Scenario: Không tự áp dụng
- **WHEN** người dùng áp dụng "Quiet system", thoát app rồi mở lại Log Space
- **THEN** Filter rỗng, và "Quiet system" vẫn có trong menu

#### Scenario: Đổi điều kiện bỏ tên
- **WHEN** dòng đầu mục Filter ghi "Quiet system" và người dùng chọn "Hide tag “Zygote”"
- **THEN** dòng đầu không còn ghi "Quiet system"

### Requirement: Xoá một Saved Filter
Chọn một mục trong menu con "Delete" SHALL xoá Saved Filter đó, không hỏi xác nhận. Thông báo SHALL ghi "Deleted “<tên>”", và Undo SHALL đưa nó về. Xoá SHALL NOT đổi Filter đang áp dụng.

#### Scenario: Xoá
- **WHEN** người dùng chọn "Delete" › "Quiet system"
- **THEN** "Quiet system" không còn trong menu, Filter hiện tại không đổi, và ⌘Z đưa "Quiet system" về
