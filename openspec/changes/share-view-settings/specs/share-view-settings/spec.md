## ADDED Requirements

### Requirement: Nội dung của View Settings Text
View Settings Text SHALL là một đoạn TOML có bảng `[view]` với `version` (số nguyên, hiện là 1), `format` (tên Log Format của view lúc copy) và `parts`, và SHALL có thể có các bảng `[scope]`, `[filter]`, `[search]`, `[highlights]`, `[columns]`. Mỗi cột SHALL được viết bằng tên ở Column Header, với các key `show`, `hide` (Filter Value) và `show_contains`, `hide_contains` (Custom Value); giá trị Off SHALL NOT được ghi. `[filter]` SHALL có thể có `time_from`, `time_to` đúng như người dùng đã gõ. `[search]` SHALL có `text`, `regex` và `colors` chỉ gồm các Phrase mà người dùng đã chọn màu. `[highlights]` SHALL có `rules` theo thứ tự, mỗi phần tử một dòng dạng `<màu> <điều kiện>` như Copy của mục Highlights, rule đang tắt bắt đầu bằng chữ `off`, và `template` là tên Highlight Template đang theo nếu có. `[columns]` SHALL có `hidden` là các cột đang tắt. Text SHALL NOT chứa dòng log, điều kiện SOURCE, đường dẫn file, Device, lệnh, Log Format, Bookmark, Marker, Text Highlight, Focus Find hay độ rộng cột.

#### Scenario: Đủ các phần
- **WHEN** Log Space đọc bằng Log Format "Android logcat", Scope ẩn TAG `chatty`, Filter hiện LEVEL `E`, Search `timeout && payment` với màu chọn `#E5484D` cho `timeout`, một Highlight Rule `red-strong LEVEL = E`, cột PID tắt, và người dùng copy mọi phần
- **THEN** text có `version = 1`, `format = "Android logcat"`, `TAG.hide = ["chatty"]` trong `[scope]`, `LEVEL.show = ["E"]` trong `[filter]`, `text = "timeout && payment"`, `regex = false` và `colors` có `timeout`, `rules` có `"red-strong LEVEL = E"`, và `hidden = ["PID"]`

#### Scenario: Không mang nguồn
- **WHEN** Scope của Live Log Space có một source bị bỏ tick và người dùng copy phần Scope
- **THEN** text không có điều kiện SOURCE nào

#### Scenario: Màu sinh tự động không được ghi
- **WHEN** Search là `error && timeout` và người dùng chưa chọn màu cho Phrase nào
- **THEN** `[search]` không có `colors`

### Requirement: Menu vùng trống của Side Panel
Chuột phải vào chỗ trống của bất kỳ Side Panel nào của tab log (Scope, Filter, Highlights, Columns) SHALL mở cùng một menu gồm "Copy <tên panel> as View Settings", "Copy View Settings…" và "Paste View Settings…". Ở panel Highlights, các mục sẵn có (Copy all, Paste, Paste and replace all) SHALL vẫn ở trên, ngăn với ba mục này bằng một vạch. Menu chuột phải của tab và của Log Space trên sidebar SHALL NOT có các mục này.

#### Scenario: Cùng menu ở mọi panel
- **WHEN** người dùng chuột phải vào chỗ trống của panel Columns
- **THEN** menu có "Copy Columns as View Settings", "Copy View Settings…" và "Paste View Settings…"

#### Scenario: Highlights giữ mục cũ
- **WHEN** người dùng chuột phải vào chỗ trống của panel Highlights
- **THEN** menu có Copy all, Paste, Paste and replace all, một vạch, rồi "Copy Highlights as View Settings", "Copy View Settings…", "Paste View Settings…"

### Requirement: Copy View Settings
"Copy View Settings…" (ở menu vùng trống của Side Panel và ở Command Palette, "View: Copy View Settings…") SHALL mở một sheet gồm một ô tick cho mỗi phần không rỗng, đúng đoạn text sẽ được chép, độ dài của nó, và nút Copy. Đổi ô tick SHALL đổi text xem trước ngay. Copy SHALL chép đúng text đang xem trước vào clipboard. Khi text dài hơn 4.000 ký tự, sheet SHALL báo text dài cho chat. Các ô tick SHALL được nhớ cho lần copy sau. View được copy SHALL là view đang hiện (tab Log Space hoặc File View).

#### Scenario: Bỏ một phần
- **WHEN** người dùng mở "Copy View Settings…", bỏ tick Highlights và bấm Copy
- **THEN** clipboard chứa text không có `[highlights]` và `parts` không có `"highlights"`

#### Scenario: Phần rỗng không hiện
- **WHEN** Log Space không có Search và người dùng mở "Copy View Settings…"
- **THEN** sheet không có ô tick Search

### Requirement: Copy một phần
"Copy <tên panel> as View Settings" ở menu vùng trống của panel đó, và các lệnh Command Palette "View: Copy Scope as View Settings", "View: Copy Filter as View Settings", "View: Copy Search as View Settings", "View: Copy Highlights as View Settings", "View: Copy Columns as View Settings", SHALL chép ngay, không qua sheet, text chỉ có `[view]` và phần đó, và SHALL hiện toast nói đã chép. Phần Filter SHALL gồm cả Time Range. "Copy all" của panel Highlights SHALL vẫn chép các dòng rule trần như trước.

#### Scenario: Chỉ Scope
- **WHEN** người dùng chuột phải chỗ trống của panel Scope và chọn "Copy Scope as View Settings"
- **THEN** clipboard chứa text có `[view]` với `parts = ["scope"]`, có `[scope]`, không có phần nào khác, và toast "Copied the Scope as View Settings" hiện

### Requirement: Nhận diện View Settings Text khi dán
Khi bàn phím ở Main View hoặc ở hàng của Bottom View (không ở ô chữ), ⌘V SHALL đọc clipboard và, nếu sau khi làm sạch nó đọc được thành TOML có bảng `[view]` với `version`, SHALL mở sheet Paste; nếu không, ⌘V SHALL làm như trước. Làm sạch SHALL bỏ code fence (```` ``` ````, `~~~`), dấu trích `> ` đầu mọi dòng, khoảng trắng không ngắt và ký tự độ rộng 0, và đổi nháy cong thành nháy thẳng. Menu vùng trống của Side Panel và Command Palette SHALL có "Paste View Settings…"; khi clipboard không phải View Settings Text, nó SHALL báo "The clipboard holds no view settings" và không đổi gì. Ứng dụng SHALL NOT tự đọc clipboard khi không có thao tác dán của người dùng.

#### Scenario: Dán từ Slack
- **WHEN** clipboard chứa View Settings Text nằm trong ```` ``` ```` và nháy đã bị đổi thành “ ”, và người dùng bấm ⌘V trên Main View
- **THEN** sheet Paste mở với các phần đọc đúng

#### Scenario: Dán trong ô Search
- **WHEN** bàn phím ở ô Search và clipboard chứa View Settings Text
- **THEN** ⌘V dán text vào ô Search và không mở sheet

#### Scenario: Clipboard là chữ thường
- **WHEN** clipboard chứa "hello" và người dùng chọn "Paste View Settings…" ở Command Palette
- **THEN** app báo "The clipboard holds no view settings" và không có gì đổi

### Requirement: Sheet Paste xem trước và chọn
Sheet Paste SHALL liệt kê mỗi phần có trong text một hàng gồm ô tick (mặc định tick), lựa chọn Replace hoặc Add, và mô tả trước → sau bằng chữ. Mặc định SHALL là Add cho Scope, Highlights và Columns, Replace cho Filter (kèm Time Range); Search SHALL chỉ có Replace. Sheet SHALL liệt kê những gì sẽ bị bỏ qua và lý do, các key không hiểu, và ghi chú khi Log Format khác. Cancel SHALL không đổi gì. Apply SHALL áp mọi phần đang tick như một bước Undo duy nhất và hiện toast có số mục bị bỏ qua và nút Undo.

#### Scenario: Xem trước rồi áp
- **WHEN** Filter hiện chưa có gì, text có `LEVEL.show = ["E", "F"]`, và người dùng mở sheet Paste
- **THEN** hàng Filter ghi "LEVEL: show E, F (now: nothing)"; bấm Apply thì Filter hiện LEVEL E và F

#### Scenario: Một Undo cho tất cả
- **WHEN** người dùng áp text có Scope, Filter, Search và Highlights rồi bấm ⌘Z
- **THEN** Scope, Filter, Time Range, Search, Highlight Rules (cả việc theo Template) và cột trở lại đúng như trước khi áp

#### Scenario: Cancel
- **WHEN** người dùng mở sheet Paste rồi bấm Cancel
- **THEN** không có gì của view đổi

### Requirement: Thay và gộp
Replace SHALL thay phần đó của view bằng phần trong text. Add trên Scope hoặc Filter SHALL gộp giá trị theo từng cột; khi cùng một giá trị có trạng thái khác trong text, trạng thái trong text SHALL thắng và sheet SHALL liệt kê nó. Add trên Highlights SHALL nối rule vào cuối danh sách, rule có điều kiện đã có (không phân biệt hoa thường) thì nhận màu trong text. Add trên Columns SHALL tắt các cột được liệt kê và SHALL NOT bật cột nào. Áp phần Search SHALL ghi một mục Search History như khi nhấn Enter. Khi Filter hoặc Search được áp và Bottom View đang ẩn, Bottom View SHALL mở.

#### Scenario: Gộp Scope với trạng thái khác
- **WHEN** Scope đang hiện TAG `Payment`, text có `TAG.hide = ["Payment", "chatty"]` và người dùng áp với Add
- **THEN** Scope ẩn TAG `Payment` và `chatty`, và sheet đã ghi "TAG Payment: Show → Hide"

#### Scenario: Gộp Highlight Rule
- **WHEN** danh sách có `orange timeout` và text có `rules = ["red timeout", "blue GC_"]`, áp với Add
- **THEN** rule `timeout` đổi sang đỏ và `blue GC_` được thêm vào cuối

### Requirement: Báo khi khác Log Format, thiếu cột hay thiếu giá trị
Khi `view.format` khác tên Log Format của view, sheet SHALL ghi "Made for <format>; this Log Space reads with <format>" và SHALL NOT từ chối vì điều đó. Cột SHALL được so theo tên, không phân biệt hoa thường. Điều kiện trên cột không có SHALL bị bỏ qua và liệt kê "Skipped: column `<tên>` — not in this log"; Highlight Rule không đọc được với các cột của view SHALL bị bỏ qua và liệt kê. Trên cột quá 1.000 giá trị, Custom Value SHALL được áp và Filter Value SHALL bị bỏ qua với lý do "too many values". Giá trị chưa thấy trong log SHALL vẫn được áp và SHALL được ghi "not seen yet". Time Range không đọc được SHALL bị bỏ qua với lý do; mốc tương đối SHALL được ghi là tính từ dòng mới nhất ở đây. Regex không biên dịch được SHALL làm phần Search bị bỏ qua với lỗi của regex.

#### Scenario: Cột không có
- **WHEN** text có `PID.hide = ["1234"]` trong `[filter]` và Log Space không có cột PID
- **THEN** sheet liệt kê "Skipped: column `PID` — not in this log" và các điều kiện khác vẫn được áp

#### Scenario: Khác Log Format
- **WHEN** text có `format = "Android logcat"` và Log Space đọc bằng "nginx access"
- **THEN** sheet có ghi chú khác Log Format, cột trùng tên vẫn được áp, Log Format của Log Space không đổi

#### Scenario: Giá trị chưa thấy
- **WHEN** text có `TAG.show = ["NewService"]` và log chưa có dòng nào với TAG đó
- **THEN** điều kiện được áp và sheet ghi `NewService` là "not seen yet"

### Requirement: Highlight Template trùng tên
Paste SHALL NOT tạo, đổi tên hay sửa Highlight Template nào. Sau khi áp, nếu danh sách (không tính bật/tắt) giống hệt Template mà `highlights.template` nêu tên trong Log Format của view, Log Space SHALL theo Template đó và sheet SHALL báo trước điều này. Nếu tên trùng nhưng rule khác, danh sách SHALL là của riêng Log Space (●) và sheet SHALL ghi "Differs from your Template <tên>"; ô tên của "Save as new template" SHALL được điền sẵn tên đó, thêm số khi tên đã có.

#### Scenario: Giống hệt Template cùng tên
- **WHEN** format có Template "Crash triage" với đúng các rule trong text và người dùng áp với Replace
- **THEN** Log Space theo Template "Crash triage" và không có dấu ●

#### Scenario: Trùng tên khác rule
- **WHEN** Template "Crash triage" của người nhận có rule khác text
- **THEN** sau khi áp, Log Space có danh sách riêng (●), Template "Crash triage" không đổi

### Requirement: Không tự lưu Saved Scope
Paste SHALL NOT tạo Saved Scope và SHALL NOT đặt Saved Scope mặc định. Khi phần Scope được áp, toast SHALL có "Save as Saved Scope…" mở ô lưu của mục Scope.

#### Scenario: Lưu sau khi dán
- **WHEN** người dùng áp text có Scope rồi chọn "Save as Saved Scope…" trên toast
- **THEN** ô lưu Saved Scope của mục Scope mở; chưa có Saved Scope nào được tạo trước khi người dùng lưu

### Requirement: Text dán vào chỉ là dữ liệu
Text SHALL được đọc theo một schema cố định; key không biết SHALL được liệt kê là "Not understood" và SHALL NOT có tác dụng. Không phần nào của text SHALL được chạy như lệnh, mở như file hay URL, gửi tới Terminal, Remote Command, Device hay plugin. Text có `version` lớn hơn bản app biết SHALL bị từ chối với "Made by a newer version of the app" và không có gì được áp. Text SHALL bị từ chối, không áp phần nào, khi vượt giới hạn: quá 64 KiB, quá 64 cột một phần, quá 500 giá trị một cột, quá 200 Highlight Rule, chuỗi quá 1.000 ký tự, chữ Search quá 4.000 ký tự; thông báo SHALL nêu giới hạn bị vượt. Regex trong text SHALL được biên dịch với cùng giới hạn kích thước như Search; regex vượt giới hạn SHALL làm phần đó bị bỏ qua. Ký tự điều khiển, ký tự đổi chiều chữ (bidi) và ký tự độ rộng 0 trong giá trị SHALL hiện dạng thoát trong sheet; text có ký tự NUL SHALL bị từ chối.

#### Scenario: Key lạ
- **WHEN** text có thêm bảng `[run]` với `cmd = "rm -rf ~"`
- **THEN** sheet liệt kê "Not understood: `[run]`" và không có gì được chạy

#### Scenario: Quá lớn
- **WHEN** text dài 200 KiB
- **THEN** app từ chối với thông báo nêu giới hạn 64 KiB và view không đổi

#### Scenario: Regex có nhiều lồng nhau
- **WHEN** text có `regex = true` và `text = "(a+)+$"`, người dùng áp lên log 10 triệu dòng
- **THEN** Search chạy ở nền như khi gõ, giao diện không bị treo

#### Scenario: Ký tự đổi chiều
- **WHEN** một Custom Value trong text chứa U+202E
- **THEN** sheet hiện giá trị với `\u{202E}` ở chỗ ký tự đó

#### Scenario: Version mới hơn
- **WHEN** text có `version = 2` và app chỉ biết version 1
- **THEN** app báo "Made by a newer version of the app" và không áp gì
