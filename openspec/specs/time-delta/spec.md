# time-delta Specification

## Purpose
TBD - created by archiving change line-time-deltas. Update Purpose after archive.
## Requirements
### Requirement: Δt của Line Selection ở status bar
Khi Line Selection có từ hai dòng, status bar SHALL ghi số dòng được chọn và khoảng thời gian giữa timestamp sớm nhất và timestamp muộn nhất của các dòng đó, dạng "N lines · Δt <khoảng>". Continuation Line SHALL dùng timestamp của Parent Line. Khi Line Selection có một dòng hoặc không có, status bar SHALL NOT ghi Δt. Khi không dòng nào trong vùng chọn có timestamp, status bar SHALL chỉ ghi số dòng.

#### Scenario: Hai dòng liền nhau
- **WHEN** người dùng chọn ở Gutter dòng 40 (`10:00:00.100`) và dòng 41 (`10:00:02.484`)
- **THEN** status bar ghi "2 lines · Δt 2.4 s"

#### Scenario: Một đoạn dòng
- **WHEN** người dùng chọn dòng 100 tới 180, dòng 100 có `10:00:00` và dòng 180 có `10:03:20`
- **THEN** status bar ghi "81 lines · Δt 3 m 20 s"

#### Scenario: Các dòng rời nhau
- **WHEN** người dùng ⌘-click dòng 500 (`10:05:00`) rồi dòng 20 (`10:00:00`)
- **THEN** status bar ghi "2 lines · Δt 5 m 00 s", không phải số âm

#### Scenario: Một dòng
- **WHEN** Line Selection chỉ có dòng 40
- **THEN** status bar không ghi Δt

#### Scenario: Bỏ chọn
- **WHEN** status bar đang ghi "2 lines · Δt 2.4 s" và người dùng nhấn Esc để bỏ Line Selection
- **THEN** status bar trở lại ghi số dòng của view như trước

### Requirement: Dải Time trong Inspector
Inspector SHALL có một dải Time phía trên text của dòng hiện tại, liệt kê các khoảng thời gian từ một dòng mốc tới dòng hiện tại, mỗi mốc một dòng, theo thứ tự:
1. "Since previous line": dòng có timestamp gần nhất phía trên trong view.
2. "Since previous <giá trị> line": dòng gần nhất phía trên có cùng giá trị MODULE, nhãn ghi chính giá trị đó.
3. "Since previous line of this file": dòng gần nhất phía trên thuộc cùng Source File; chỉ có trong Log Space có từ hai file.
4. "Since first line" trong Static Log Space: dòng đầu tiên của Log Space. Trong Live Log Space thay bằng "Since last Break": dòng ngay sau Break gần nhất phía trên.

Mốc nào không tồn tại SHALL bị bỏ hẳn khỏi dải. Khi dòng hiện tại là Continuation Line, dải SHALL tính theo Parent Line của nó. Khi dòng hiện tại không có timestamp và không có Parent Line, dải SHALL NOT hiện. Dải Time SHALL NOT là một phần của text bôi được của Inspector.

#### Scenario: Dòng giữa file static
- **WHEN** dòng hiện tại là dòng 500 của một Static Log Space một file, MODULE `DB`, sau dòng 499 12 ms, sau dòng `DB` trước đó 1.24 s, sau dòng đầu 14 phút 32.1 giây
- **THEN** dải Time ghi "Since previous line +12 ms", "Since previous DB line +1.2 s" và "Since first line +14 m 32 s", không có dòng "of this file"

#### Scenario: Log Space nhiều file
- **WHEN** dòng hiện tại thuộc `api.log` trong Log Space gộp `api.log` và `worker.log`
- **THEN** dải Time có thêm "Since previous line of this file"

#### Scenario: Dòng đầu tiên
- **WHEN** dòng hiện tại là dòng đầu tiên của Log Space
- **THEN** dải Time không có "Since previous line" và không có "Since first line"

#### Scenario: File không có MODULE
- **WHEN** dòng hiện tại không có giá trị MODULE
- **THEN** dải Time không có dòng "Since previous … line" theo module

#### Scenario: Live Log Space
- **WHEN** dòng hiện tại ở Live Log Space, phía trên có Break "rotated" cách 40 giây
- **THEN** dải Time ghi "Since last Break +40 s" và không có "Since first line"

#### Scenario: Live chưa có Break
- **WHEN** dòng hiện tại ở Live Log Space và phía trên không có Break nào
- **THEN** dải Time không có dòng thứ tư

#### Scenario: Continuation Line
- **WHEN** người dùng bấm vào một dòng stack trace có Parent Line là dòng 40
- **THEN** dải Time ghi các khoảng của dòng 40

#### Scenario: Chép text của Inspector
- **WHEN** người dùng chọn hết text trong Inspector rồi nhấn ⌘C
- **THEN** clipboard chỉ chứa text của dòng và các Continuation Line, không có nội dung của dải Time

### Requirement: Bấm một dòng của dải Time để tới dòng mốc
Mỗi dòng của dải Time đang hiện một khoảng thời gian SHALL bấm được. Bấm SHALL đặt dòng mốc của nó làm dòng hiện tại và đưa nó vào tầm nhìn của Main View; dải Time SHALL tính lại theo dòng mới.

#### Scenario: Tới dòng cùng module
- **WHEN** dòng hiện tại là 500, dải Time ghi "Since previous DB line +1.2 s" với mốc là dòng 441, và người dùng bấm dòng đó
- **THEN** dòng hiện tại là 441, Main View cuộn tới dòng 441, và dải Time ghi các khoảng của dòng 441

#### Scenario: Tới dòng đầu
- **WHEN** người dùng bấm "Since first line"
- **THEN** dòng đầu tiên của Log Space là dòng hiện tại

### Requirement: Tìm dòng mốc không chặn giao diện
Tìm dòng cùng MODULE và dòng cùng Source File SHALL chạy nền, lùi từ dòng hiện tại và dừng sau tối đa 200 000 dòng. Trong lúc tìm, chỗ khoảng thời gian SHALL ghi "…". Khi không tìm thấy trong giới hạn, chỗ đó SHALL ghi "none nearby" và dòng đó của dải SHALL NOT bấm được. Khi dòng hiện tại đổi trong lúc đang tìm, kết quả của lần tìm cũ SHALL bị bỏ. Việc tìm SHALL chỉ chạy khi Inspector đang hiện.

#### Scenario: Đang tìm
- **WHEN** dòng `DB` gần nhất phía trên cách 150 000 dòng và người dùng vừa bấm dòng hiện tại
- **THEN** dải Time ghi "Since previous DB line …" rồi đổi thành khoảng thời gian khi tìm xong, và trong lúc đó người dùng vẫn cuộn được

#### Scenario: Quá giới hạn
- **WHEN** không có dòng `DB` nào trong 200 000 dòng phía trên
- **THEN** dải Time ghi "Since previous DB line none nearby", và bấm vào đó không làm gì

#### Scenario: Đổi dòng trong lúc tìm
- **WHEN** đang tìm cho dòng 900 000 và người dùng bấm dòng 10
- **THEN** dải Time chỉ hiện kết quả của dòng 10

### Requirement: Định dạng khoảng thời gian
Khoảng thời gian ở status bar và ở dải Time SHALL dùng cùng định dạng với dấu khoảng lặng của Main View: dưới 1 giây theo mili giây khi timestamp có phần nhỏ hơn giây (ví dụ "12 ms"); từ 1 giây đến dưới 60 giây theo giây, có một chữ số thập phân khi timestamp có phần nhỏ hơn giây; từ 60 giây đến dưới 1 giờ theo phút và giây; từ 1 giờ đến dưới 1 ngày theo giờ và phút; từ 1 ngày theo ngày và giờ. Dải Time SHALL ghi dấu "+" trước khoảng, và dấu "−" khi dòng mốc có timestamp muộn hơn dòng hiện tại. Status bar SHALL ghi "Δt" và khoảng không có dấu.

#### Scenario: Giờ và phút
- **WHEN** dòng hiện tại sau dòng đầu tiên 2 giờ 5 phút 30 giây
- **THEN** dải Time ghi "Since first line +2 h 05 m"

#### Scenario: Đồng hồ lệch
- **WHEN** trong Log Space gộp, dòng ngay phía trên có timestamp muộn hơn dòng hiện tại 0.3 giây
- **THEN** dải Time ghi "Since previous line −300 ms"

