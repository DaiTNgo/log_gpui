# text-marker

## Purpose
Marker tô màu đoạn text đã chọn trong một dòng: cách tô bằng phím và thanh màu, đổi màu và gỡ, chỗ Marker đứng so với Highlight Rule, và việc nhớ Marker.

## Requirements
### Requirement: Marker tô màu đoạn text đã chọn
Hệ thống SHALL cho người dùng tô một màu lên đoạn text đã chọn trong một dòng, gọi là Marker. Marker SHALL NOT trải qua nhiều dòng: khi vùng chọn text qua nhiều dòng, phím `M`, "Mark here" và thanh màu SHALL NOT tạo Marker nào. Muốn giữ một đoạn nhiều dòng thì người dùng tạo Bookmark (xem bookmark). Một dòng SHALL có được nhiều Marker.

#### Scenario: Tô một đoạn
- **WHEN** người dùng chọn `payment_id=123` trong dòng 42 và chọn màu cam
- **THEN** chỉ đoạn `payment_id=123` của dòng 42 có nền cam

#### Scenario: Vùng chọn qua nhiều dòng
- **WHEN** người dùng chọn text từ giữa dòng 3 tới giữa dòng 5 rồi nhấn `M`
- **THEN** không có Marker nào được tạo

### Requirement: Một phím cho mỗi cách tô
Mỗi cách tô SHALL có một phím riêng. Khi có vùng chọn text trong một dòng và không ô nhập nào giữ con trỏ:
- `M` SHALL tô Marker lên vùng chọn bằng màu dùng gần nhất. Nhấn `M` lần nữa ngay sau đó SHALL đổi Marker vừa tô sang màu kế tiếp trong các màu dùng gần đây, rồi quay vòng.
- `H` SHALL tạo Text Highlight cho text đã chọn bằng màu dùng gần nhất cho Text Highlight.

Hai phím SHALL là lệnh trong Keymap và đổi được.

#### Scenario: Tô bằng M
- **WHEN** màu dùng gần nhất là cam, người dùng chọn `timeout` ở dòng 42 rồi nhấn `M`
- **THEN** `timeout` ở dòng 42 có Marker cam

#### Scenario: Nhấn M lần nữa để đổi màu
- **WHEN** ngay sau đó người dùng nhấn `M` lần nữa
- **THEN** Marker đó đổi sang màu kế tiếp, không có Marker thứ hai

#### Scenario: Đang gõ trong ô Search
- **WHEN** con trỏ đang ở ô Search và người dùng gõ `M`
- **THEN** chữ `M` vào ô Search và không có Marker nào được tạo

### Requirement: Thanh màu nổi khi chọn text
Chọn text SHALL NOT tự mở thanh màu hay bất cứ gì, ở Parsed View lẫn Bottom View, dù chọn bằng chuột hay bàn phím. Thanh màu nổi SHALL mở cạnh vùng chọn khi người dùng:
- chọn "Color…" trong Selection Menu, hoặc
- dùng lệnh "Mark: Color Selection…".

Thanh màu gồm lựa chọn "This line only" / "Everywhere", các màu dùng gần đây, nút mở Highlight Palette và nút mở color picker. Selection Menu SHALL cho tô Marker ("Mark here") mà không cần mở thanh màu.

#### Scenario: Chọn để copy
- **WHEN** người dùng kéo chọn text trong Parsed View rồi nhả chuột
- **THEN** text được chọn và không có thanh màu nào hiện

#### Scenario: Mở thanh từ menu rồi tô
- **WHEN** người dùng chọn text, chuột phải, chọn "Color…" rồi bấm màu đầu tiên trên thanh
- **THEN** đoạn đó được tô màu đó và thanh nổi đóng lại

#### Scenario: Bỏ chọn
- **WHEN** thanh màu đang mở và người dùng bấm ra ngoài vùng chọn
- **THEN** thanh nổi đóng và không có Marker nào được tạo

### Requirement: Đổi màu và gỡ Marker
Bấm (không kéo) lên một Marker SHALL mở thanh màu để đổi màu hoặc gỡ Marker đó. Selection Menu mở trên một Marker SHALL có "Remove marker". "Remove marker" SHALL gỡ cả Marker chứa vị trí đó. Tô chồng lên một Marker cũ SHALL cắt Marker cũ; phần chồng nhận màu mới.

#### Scenario: Gỡ Marker
- **WHEN** người dùng chuột phải lên một Marker và chọn "Remove marker"
- **THEN** Marker đó biến mất, các Marker khác trên dòng vẫn còn

#### Scenario: Đổi màu bằng cách bấm
- **WHEN** người dùng bấm lên một Marker đỏ và chọn màu xanh trên thanh màu
- **THEN** Marker đó thành màu xanh

#### Scenario: Tô chồng
- **WHEN** `abcdef` có Marker đỏ và người dùng tô xanh lên `cd`
- **THEN** `ab` và `ef` đỏ, `cd` xanh

### Requirement: Marker giống nhau ở Parsed View và Bottom View
Hệ thống SHALL hiện Marker ở cả Parsed View và Bottom View tại đúng các ký tự đã tô. Marker SHALL chỉ đặt được trên text mà một ô hiện; khoảng trắng hay dấu phân cách giữa các trường SHALL NOT tô được.

#### Scenario: Tô trong view, xem trong Bottom View
- **WHEN** người dùng tô `timeout` trong ô MESSAGE của view và dòng đó có trong Focus Tab đang mở
- **THEN** chữ `timeout` của dòng đó trong Bottom View có cùng màu

### Requirement: Marker nằm trên Highlight Rule
Hệ thống SHALL vẽ màu Marker trên màu Highlight Rule, màu hàng đang chọn và màu Match của Search.

#### Scenario: Hàng được tô có Marker
- **WHEN** một hàng được Highlight Rule tô cam và có Marker xanh trên một đoạn
- **THEN** đoạn đó hiện xanh, phần còn lại của hàng hiện cam

### Requirement: Không có danh sách Marker
Hệ thống SHALL NOT có panel hay danh sách Marker, và Marker SHALL NOT có ghi chú. Bookmarks Tab SHALL chỉ liệt kê Bookmark, không liệt kê Marker. Overview ruler SHALL hiện một vạch màu cho mỗi dòng có Marker; bấm vạch SHALL cuộn tới dòng đó.

#### Scenario: Context sidebar
- **WHEN** người dùng mở context sidebar
- **THEN** không có mục Marker

#### Scenario: Nhảy bằng ruler
- **WHEN** người dùng bấm vạch màu trên overview ruler
- **THEN** canvas cuộn tới dòng có Marker đó

### Requirement: Level Marker
Hệ thống SHALL tự đặt Level Marker ở Gutter của dòng có level lỗi hoặc cảnh báo, dựa trên nghĩa của level. Người dùng SHALL NOT đặt hay gỡ Level Marker, và Level Marker SHALL NOT tính là Marker.

#### Scenario: Dòng lỗi
- **WHEN** dòng có level `FATAL`
- **THEN** Gutter có Level Marker lỗi, và menu chuột phải không có "Remove marker" cho nó

### Requirement: Marker được nhớ
Hệ thống SHALL tự lưu Marker theo dòng của từng file và khôi phục khi mở lại file hoặc khởi động lại ứng dụng.

#### Scenario: Khởi động lại
- **WHEN** người dùng tô ba đoạn trong `api.log`, thoát rồi mở lại ứng dụng
- **THEN** ba Marker vẫn ở đúng chỗ

### Requirement: Lệnh mở thanh màu cho vùng chọn
Hệ thống SHALL có lệnh "Mark: Color Selection…" trong Command Palette và Keymap, phím mặc định `cmd-shift-h`. Khi có vùng chọn text khác rỗng trong một dòng (Parsed View hoặc Bottom View), lệnh SHALL mở thanh màu cho vùng chọn đó, cạnh vùng chọn, với lựa chọn "This line only" / "Everywhere" như khi thanh tự mở. Khi không có vùng chọn, lệnh SHALL NOT làm gì.

#### Scenario: Tô bằng lệnh
- **WHEN** người dùng chọn `timeout` ở dòng 3 rồi bấm `cmd-shift-h` và chọn màu đỏ
- **THEN** `timeout` ở dòng 3 có Marker đỏ và thanh màu đóng lại

#### Scenario: Mở thanh cho vùng chọn trong Bottom View
- **WHEN** người dùng kéo chọn text trong một dòng của Bottom View rồi bấm `cmd-shift-h`
- **THEN** thanh màu mở cho đúng vùng chọn đó

#### Scenario: Không có vùng chọn
- **WHEN** người dùng bấm `cmd-shift-h` khi không có text nào được chọn
- **THEN** không có thanh màu nào hiện

