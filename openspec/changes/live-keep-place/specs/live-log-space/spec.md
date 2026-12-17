## ADDED Requirements

### Requirement: Giữ chỗ đang đọc khi không Follow
Khi Follow đang tắt, mỗi build mới của một Live Log Space SHALL giữ nguyên trên màn hình dòng log ở đầu view, và SHALL giữ Line Selection trên đúng các dòng log đã chọn. Dòng log được nhận diện theo file và vị trí của dòng trong file đó, SHALL NOT theo số row. Điều này SHALL đúng khi dòng mới của một file khác được trộn theo thời gian vào phía trên view, khi dòng cũ rời Live Window, và khi Load more đọc thêm dòng ở phía trên.
- Nếu một dòng đang hiện trong view đã rời Live Window, view SHALL tới dòng cũ nhất còn giữ, dưới Break báo rằng dòng cũ hơn đã rời đi.
- Nếu dòng đang chọn (dòng Inspector hiện) đã rời Live Window, nó SHALL chuyển tới dòng cũ nhất còn giữ. Những dòng của Line Selection đã rời SHALL bị bỏ khỏi Line Selection; nếu không còn dòng nào, Line Selection SHALL bị xoá.
- Số dòng mới hiện cạnh nút Follow SHALL chỉ đếm những dòng tới ở phía dưới dòng ở đầu view.
- Quy tắc này SHALL áp cho Log Space và cho File View của từng file. Khi Follow bật, view SHALL vẫn đứng ở dòng mới nhất như hiện nay.

#### Scenario: Dòng của file khác chen vào phía trên
- **WHEN** "api-prod" có `app.log` và `worker.log`, người dùng đã cuộn lên để `app.log` dòng 812 ở đầu view, và `worker.log` nhận dòng mới có thời gian sớm hơn dòng 812
- **THEN** `app.log` dòng 812 vẫn ở đầu view, và các dòng mới của `worker.log` nằm phía trên, ngoài màn hình

#### Scenario: Dòng đang chọn đứng yên
- **WHEN** Follow tắt, người dùng đã chọn `worker.log` dòng 40, và một build mới chèn 25 dòng phía trên dòng đó
- **THEN** Line Selection vẫn là `worker.log` dòng 40, và dòng đó vẫn ở cùng chỗ trên màn hình

#### Scenario: Dòng cũ rời Live Window
- **WHEN** Follow tắt, `app.log` vượt Live Window, và 10.000 dòng cũ nhất của nó bị bỏ, nhưng dòng ở đầu view vẫn còn giữ
- **THEN** view không nhảy: dòng ở đầu view vẫn là dòng đó

#### Scenario: Dòng đang hiện đã rời Live Window
- **WHEN** Follow tắt, view đang ở những dòng cũ nhất của `app.log`, và vài dòng trong số đó rời Live Window
- **THEN** view tới dòng cũ nhất còn giữ, và Break ở đầu view báo rằng dòng cũ hơn đã rời đi

#### Scenario: Follow bật
- **WHEN** Follow đang bật và dòng mới tới
- **THEN** view vẫn đứng ở dòng mới nhất

#### Scenario: Số dòng mới không đếm dòng chèn phía trên
- **WHEN** Follow tắt, và một build mới thêm 30 dòng phía trên dòng ở đầu view và 5 dòng phía dưới
- **THEN** số dòng mới tăng thêm 5

#### Scenario: File View
- **WHEN** người dùng mở File View của `app.log`, Follow tắt, và `app.log` vượt Live Window
- **THEN** dòng ở đầu File View vẫn là dòng đó, nếu dòng đó còn được giữ
