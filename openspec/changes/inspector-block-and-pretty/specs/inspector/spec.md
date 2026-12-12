## MODIFIED Requirements

### Requirement: Inspector luôn hiện đủ text
Inspector SHALL hiện text lưu trữ của dòng đang xem, kèm mọi Continuation Line của nó, đúng từng ký tự, mỗi dòng có số dòng. Khi khối có từ hai dòng, hàng của dòng hiện tại SHALL được tô nền để phân biệt với các dòng khác của khối. Dòng dài SHALL xuống dòng trong Inspector và SHALL NOT bị cắt. Header SHALL ghi Source File và số dòng. Inspector SHALL NOT có nút Copy: người dùng chọn text trong Inspector rồi chép như mọi chỗ khác. Inspector SHALL tô Syntax Color, Marker, Text Highlight và Match như view. Khi công tắc Pretty bật, cách trình bày đoạn JSON của một dòng SHALL theo requirement "Công tắc Pretty"; mọi ký tự của text lưu trữ SHALL vẫn hiện đủ và theo đúng thứ tự.

#### Scenario: Dòng có stack trace
- **WHEN** dòng đang xem có 4 dòng stack trace
- **THEN** Inspector hiện dòng đó và 4 dòng stack trace, đúng như trong file, không dòng nào bị cắt

#### Scenario: Chép bằng vùng chọn
- **WHEN** người dùng chọn hết text trong Inspector rồi nhấn ⌘C
- **THEN** clipboard chứa dòng đó và các Continuation Line của nó, đúng như trong file

#### Scenario: Bấm một dòng giữa stack trace
- **WHEN** dòng 312 có ba Continuation Line 313 đến 315 và người dùng bấm dòng 314
- **THEN** Inspector hiện dòng 312 đến 315, và hàng của dòng 314 được tô nền

#### Scenario: Khối một dòng
- **WHEN** dòng đang xem không có Continuation Line
- **THEN** Inspector hiện dòng đó, không tô nền

## ADDED Requirements

### Requirement: Công tắc Pretty
Header của Inspector SHALL có công tắc "Pretty", mặc định tắt, trạng thái được nhớ cho toàn ứng dụng. Khi bật, với mỗi dòng của khối có một đoạn là JSON object hoặc array hợp lệ và khác rỗng, Inspector SHALL trình bày đoạn đầu tiên như vậy thụt lề, mỗi khoá hoặc phần tử một hàng, và giữ nguyên phần trước và sau đoạn đó. Việc trình bày SHALL chỉ chèn xuống dòng và thụt lề: thứ tự khoá, số, chuỗi và escape SHALL giữ nguyên như text lưu trữ. Dòng không có đoạn JSON hợp lệ SHALL hiện như khi Pretty tắt. Chọn hết rồi chép SHALL cho đúng text lưu trữ dù Pretty bật hay tắt; chép một vùng chọn trong phần đã trình bày SHALL cho đoạn tương ứng của text lưu trữ, không có xuống dòng hay thụt lề do Pretty chèn. Marker và Text Highlight SHALL được tô đúng chỗ trong phần đã trình bày. Hệ thống SHALL có Command "Inspector: Toggle Pretty" không gán sẵn Shortcut.

#### Scenario: Bật Pretty
- **WHEN** dòng đang xem là `10:00:12 INFO req {"user":42,"items":[{"id":1}]}` và người dùng bật Pretty
- **THEN** Inspector hiện `10:00:12 INFO req {` trên hàng đầu, rồi `"user":42`, `"items"` và các phần tử của nó mỗi thứ một hàng, thụt lề theo cấp

#### Scenario: Chép cả Inspector
- **WHEN** Pretty đang bật và người dùng chọn hết text trong Inspector rồi nhấn ⌘C
- **THEN** clipboard là `10:00:12 INFO req {"user":42,"items":[{"id":1}]}`, đúng như trong file

#### Scenario: Chép một phần
- **WHEN** Pretty đang bật và người dùng bôi từ `"user"` tới hết `"items"` trên hai hàng rồi nhấn ⌘C
- **THEN** clipboard là `"user":42,"items"`

#### Scenario: Không có JSON
- **WHEN** Pretty đang bật và dòng đang xem là `connection timeout {user}`
- **THEN** Inspector hiện dòng đó như khi Pretty tắt

#### Scenario: Giữ nguyên nội dung
- **WHEN** đoạn JSON trong file là `{"b":1.50,"a":"xA"}` và Pretty bật
- **THEN** Inspector hiện khoá `b` trước khoá `a`, số ghi `1.50`, và chuỗi ghi `xA`

#### Scenario: Nhớ trạng thái
- **WHEN** người dùng bật Pretty, thoát app rồi mở lại
- **THEN** Pretty vẫn bật

#### Scenario: Marker trong JSON
- **WHEN** dòng có Marker trên `42` trong `"user":42` và Pretty bật
- **THEN** `42` được tô màu Marker trên hàng `"user":42`
