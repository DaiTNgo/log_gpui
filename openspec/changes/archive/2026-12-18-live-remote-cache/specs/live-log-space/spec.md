## ADDED Requirements

### Requirement: Dòng của Remote File và Remote Command nằm trên đĩa
Hệ thống SHALL ghi mọi dòng mà một Remote File hoặc một Remote Command của Live Log Space nhận được vào Remote Cache của nó, trên đĩa trong thư mục cache của app. Hệ thống SHALL đọc các dòng đó qua Line Index như một file local, và SHALL NOT giữ text của mọi dòng đó trong memory.

Cắt Live Window, đọc dòng cũ hơn (Backfill, Load more, Rotated File) và Clear SHALL thao tác trên Remote Cache, và SHALL NOT dựng lại text của file trong memory. Một Warm Tab của Live Log Space SHALL chỉ tính Line Index của file vào Warm Tab Budget, không tính text. Save output SHALL chép output từ Remote Cache ra file đích.

#### Scenario: Memory không tăng theo text
- **WHEN** `web1:/app/app.log` trong một Live Log Space đã nhận 100.000 dòng, mỗi dòng khoảng 125 byte
- **THEN** memory app dùng cho file đó cỡ Line Index (vài chục byte mỗi dòng), không cỡ text (khoảng 12 MB), và các dòng nằm trong Remote Cache trên đĩa

#### Scenario: Cắt Live Window
- **WHEN** Live Window là 100.000 dòng và `web1:/app/app.log` nhận thêm dòng mới vượt quá 110.000 dòng đang giữ
- **THEN** các dòng cũ nhất rời Remote Cache, view có Break "older lines left", và memory không lên gấp đôi trong lúc cắt

#### Scenario: Warm Tab tính Line Index
- **WHEN** người dùng rời tab của một Live Log Space giữ 100.000 dòng của `web1:/app/app.log`
- **THEN** phần tab đó chiếm trong Warm Tab Budget bằng phần một Static Log Space 100.000 dòng chiếm

#### Scenario: Save output
- **WHEN** người dùng chọn Save output trên `kubectl logs -f api` đang giữ 50.000 dòng
- **THEN** file `api.log` trong thư mục Downloads có đúng 50.000 dòng đó, theo thứ tự

### Requirement: Dormant Tab mở lại từ Remote Cache
Khi một tab Live Log Space thành Dormant Tab, hệ thống SHALL ngừng đọc và trả Line Index của nó. Hệ thống SHALL giữ Remote Cache của các Remote File, các Break và chỗ đã đọc tới trên Device.

Khi người dùng chọn lại tab, hệ thống SHALL hiện ngay các dòng trong Remote Cache. Sau đó hệ thống SHALL chỉ đọc từ Device phần được ghi sau chỗ đã đọc tới, không thiếu và không lặp dòng nào, sau khi kiểm tra file trên Device vẫn là file đã đọc (inode nếu biết, kích thước, hash 4 KiB đầu và 4 KiB trước chỗ đã đọc tới). Nếu không còn là file đó, hệ thống SHALL vẽ Break "rotated" hoặc "truncated" dưới các dòng trong cache, rồi đọc file mới như lần đầu. Starting Time SHALL NOT được áp lại khi file vẫn là file đã đọc.

Bookmark của dòng còn trong Remote Cache SHALL vẫn trỏ tới dòng đó.

Một Live Log Space còn theo Local Live File, Browser Console hoặc Logcat (text của chúng còn trong memory) SHALL thành Dormant như trước: bỏ mọi dòng, xoá Remote Cache của các Remote File trong nó, và theo lại các nguồn khi được chọn lại.

#### Scenario: File được ghi thêm khi tab Dormant
- **WHEN** tab "Checkout" giữ 100.000 dòng của `web1:/app/app.log` thành Dormant Tab, file được ghi thêm 5.000 dòng, rồi người dùng chọn lại tab
- **THEN** 100.000 dòng hiện ngay từ Remote Cache, chỉ 5.000 dòng mới được đọc từ `web1` và hiện bên dưới, và không dòng nào lặp

#### Scenario: Starting Time không áp lại
- **WHEN** `web1:/app/app.log` được follow với Starting Time `09:00`, tab "Checkout" thành Dormant Tab, file được ghi thêm 200 dòng, rồi người dùng chọn lại tab
- **THEN** các dòng từ 09:00 hiện ngay từ Remote Cache, chỉ 200 dòng mới được đọc từ `web1`, và app không đọc lại file từ 09:00

#### Scenario: File bị rotate khi tab Dormant
- **WHEN** tab "Checkout" là Dormant Tab, `web1:/app/app.log` bị đổi tên thành `app.log.1` và một `app.log` mới được ghi 3 dòng, rồi người dùng chọn lại tab
- **THEN** các dòng cũ hiện từ Remote Cache, có một Break "rotated", rồi 3 dòng của file mới

#### Scenario: Bookmark qua Dormant
- **WHEN** người dùng đặt Bookmark trên một dòng của `web1:/app/app.log`, tab thành Dormant Tab, rồi người dùng chọn lại tab trước khi dòng đó rời Live Window
- **THEN** Bookmark vẫn trỏ tới dòng đó và không ghi "no longer held"

#### Scenario: Chưa đọc được gì trước khi Dormant
- **WHEN** tab thành Dormant Tab khi `web1:/app/app.log` chưa đọc được dòng nào (Device chưa kết nối xong), rồi người dùng chọn lại tab
- **THEN** file được đọc từ Starting Time của nó, như khi mở lần đầu

### Requirement: Remote Command ghi vào Remote Cache
Output của một Remote Command SHALL được ghi vào Remote Cache như dòng của một Remote File, và đọc qua Line Index. Một Live Log Space có Remote Command SHALL NOT thành Warm Tab hay Dormant Tab (ADR-0026), nên Remote Cache của lệnh SHALL chỉ được dùng trong lúc tab còn mở; hệ thống SHALL NOT hiện lại output của lần chạy trước khi Live Log Space được mở lại sau khi tab cuối đã đóng.

#### Scenario: Lệnh chạy lâu
- **WHEN** `kubectl logs -f api` in 200.000 dòng trong lúc tab của nó mở, Live Window là 100.000
- **THEN** view có 100.000 dòng mới nhất, text của chúng nằm trong Remote Cache trên đĩa, và memory app dùng cỡ Line Index

#### Scenario: Mở lại sau khi đóng tab
- **WHEN** người dùng đóng tab cuối của Live Log Space có `kubectl logs -f api`, rồi mở lại Log Space đó
- **THEN** lệnh chạy lại từ đầu, view không có output của lần chạy trước, và Remote Cache cũ không còn

### Requirement: Vòng đời của Remote Cache
Remote Cache SHALL chỉ sống khi còn một tab đang mở hiển thị file của nó, và chỉ trong một lần chạy app. Hệ thống SHALL xoá Remote Cache của một file khi:
- file rời Log Space;
- Edit… làm nó thành file khác (path hoặc Device khác);
- tab cuối của Log Space đóng;
- Log Space bị xoá.

Edit… chỉ đổi Starting Time SHALL làm Remote Cache rỗng trước khi đọc lại. Rời tab, cả khi tab là Warm Tab hay Dormant Tab, SHALL NOT xoá Remote Cache.

Khi app tắt, hệ thống SHALL xoá mọi Remote Cache của lần chạy đó. Lúc mở app, hệ thống SHALL xoá mọi Remote Cache còn sót mà không có app nào đang chạy giữ. Hai Live Log Space theo cùng một file SHALL có Remote Cache riêng. Remote Cache thiếu hoặc hỏng SHALL được xử lý như chưa có: file được đọc từ Device như lần đầu, không báo lỗi.

#### Scenario: Rời tab rồi đóng tab
- **WHEN** người dùng chuyển từ tab "Checkout" có `web1:/app/app.log` sang tab khác, rồi đóng tab "Checkout"
- **THEN** Remote Cache của `app.log` còn trong lúc chỉ chuyển tab, và bị xoá khi tab đóng

#### Scenario: Edit… sang path khác
- **WHEN** người dùng dùng Edit… đổi `web1:/app/app.log` thành `web1:/app/other.log`
- **THEN** Remote Cache của `app.log` bị xoá, và `other.log` có Remote Cache mới

#### Scenario: App tắt đột ngột
- **WHEN** app bị tắt đột ngột khi đang có Remote Cache, rồi được mở lại
- **THEN** các Remote Cache của lần chạy trước bị xoá trước khi tab đầu tiên được đọc

#### Scenario: Remote Cache bị xoá bằng tay
- **WHEN** người dùng xoá thư mục `remote-cache` trong thư mục cache của app khi tab "Checkout" là Dormant Tab, rồi chọn lại tab
- **THEN** `web1:/app/app.log` được đọc từ Device như lần đầu, và không có lỗi nào

### Requirement: Ghi Remote Cache lỗi
Khi hệ thống không mở hoặc không ghi được Remote Cache của một file (đĩa đầy, thư mục không ghi được), hệ thống SHALL báo một notice nêu tên file và lý do, SHALL ngừng đọc file đó, và SHALL giữ các dòng đã có trong view. Hệ thống SHALL NOT quay về giữ dòng của file đó trong memory.

#### Scenario: Đĩa đầy
- **WHEN** đĩa đầy trong lúc `web1:/app/app.log` đang nhận dòng mới
- **THEN** app báo một notice "app.log is not read any further: could not write its Remote Cache (…)", trạng thái file là lỗi, các dòng đã hiện vẫn xem, Search và Filter được, và các file khác của Log Space vẫn đọc tiếp
