## ADDED Requirements

### Requirement: Dấu có dòng mới
Một tab Live Log Space đang mở nhưng không được xem, không bật Watch và không có Remote Command, SHALL hiện dấu "có dòng mới" khi ít nhất một Local Live File hay Remote File của nó dài hơn lúc tab bị rời. Hệ thống SHALL biết điều này chỉ bằng kích thước file, kiểm tra không thưa hơn mỗi 5 giây, và SHALL NOT đọc hay parse dòng nào của tab đó để làm việc này. Dấu SHALL mất khi tab được xem. Tab đã đóng SHALL NOT được kiểm tra.

#### Scenario: File dài ra khi đang xem tab khác
- **WHEN** tab "auth-prod" đang mở nhưng người dùng đang xem tab "checkout-prod", và `prod-4:/var/log/auth/app.log` được ghi thêm dòng
- **THEN** trong vòng 5 giây tab "auth-prod" hiện dấu "có dòng mới", và số dòng đã đọc của "auth-prod" không đổi

#### Scenario: Xem tab
- **WHEN** tab "auth-prod" có dấu "có dòng mới" và người dùng chọn tab đó
- **THEN** dấu mất và tab đọc các dòng mới như rule 44

### Requirement: Watch
Mỗi tab Live Log Space SHALL có công tắc Watch, bật/tắt từ menu chuột phải của tab và từ một nút trên status bar của tab. Tab bật Watch SHALL tiếp tục đọc file của nó khi không được xem, và SHALL NOT thành Warm Tab hay Dormant Tab khi bị rời. Watch SHALL tắt khi tab đóng, và SHALL được giữ cùng tab qua lần khởi động lại; khi app mở, tab bật Watch SHALL được đọc ngay như tab đang xem, dù không phải tab được chọn. Nhiều nhất 3 tab SHALL bật Watch cùng lúc; bật tab thứ tư SHALL hiện thông báo "Đã đủ 3 tab Watch" và SHALL NOT bật. Tab Static Log Space SHALL NOT có Watch.

#### Scenario: Watch đọc khi không xem
- **WHEN** tab "payments-prod" bật Watch, người dùng chuyển sang "checkout-prod", và `prod-5` ghi 200 dòng mới vào file của "payments-prod"
- **THEN** khi quay lại "payments-prod", 200 dòng đã có sẵn mà không phải đọc bù

#### Scenario: Watch sau khi khởi động lại
- **WHEN** tab "payments-prod" bật Watch, người dùng thoát app lúc đang xem tab "checkout-prod", rồi mở lại app
- **THEN** "payments-prod" được đọc ngay và đếm ERROR mới mà người dùng không cần chọn nó, còn các tab không Watch khác vẫn là Dormant

#### Scenario: Giới hạn 3
- **WHEN** ba tab đang bật Watch và người dùng bật Watch cho tab thứ tư
- **THEN** app hiện "Đã đủ 3 tab Watch" và tab thứ tư không bật Watch

#### Scenario: Đóng tab tắt Watch
- **WHEN** tab "payments-prod" bật Watch là tab duy nhất dùng `prod-5`, và người dùng đóng tab
- **THEN** app ngừng đọc, trả kết nối tới `prod-5`, và mở lại "payments-prod" từ sidebar thì Watch tắt

### Requirement: Remote Command đọc khi tab còn mở
Một Live Log Space có ít nhất một Remote Command SHALL tiếp tục đọc mọi file và lệnh của nó khi còn ít nhất một tab của nó mở, được xem hay không, và SHALL NOT thành Warm Tab hay Dormant Tab khi bị rời. Tab của nó SHALL hiện dấu Watch, kèm số ERROR mới như tab Watch, với tooltip nói rằng Log Space có Remote Command luôn đọc khi tab còn mở. Nó SHALL NOT tính vào giới hạn 3 tab Watch, và SHALL NOT có công tắc Watch để tắt. Đóng tab cuối của nó SHALL ngừng đọc và trả kết nối như mọi Live Log Space. Agent Tab trên Log Space như vậy SHALL đọc cả giữa các lời gọi MCP.

#### Scenario: Không mất dòng khi rời tab
- **WHEN** tab "worker" theo dõi Remote Command `kubectl logs -f worker` trên `prod-2`, người dùng chuyển sang tab "api-prod", và lệnh in ra 50 dòng
- **THEN** khi quay lại "worker", đủ 50 dòng đã có, và trong lúc rời, tab "worker" hiện dấu Watch

#### Scenario: Không tính vào giới hạn
- **WHEN** ba tab đang bật Watch và người dùng mở tab của một Log Space có Remote Command
- **THEN** Log Space đó vẫn đọc khi tab bị rời, và ba tab Watch kia không đổi

#### Scenario: Không tắt được
- **WHEN** người dùng mở menu chuột phải của tab "worker"
- **THEN** menu không có mục bật/tắt Watch

### Requirement: Số ERROR mới của tab Watch
Tab bật Watch mà không được xem SHALL đếm các dòng có LEVEL là ERROR đến sau lần cuối tab được xem, và SHALL hiện số đó màu đỏ cạnh dấu Watch khi lớn hơn 0. Số SHALL về 0 khi tab được xem.

#### Scenario: Có ERROR mới
- **WHEN** tab "payments-prod" bật Watch, người dùng đang xem tab khác, và 3 dòng ERROR mới đến
- **THEN** tab "payments-prod" hiện dấu Watch với số 3 màu đỏ, và chọn tab đó thì số mất

### Requirement: Một dấu trên mỗi tab
Mỗi tab SHALL hiện nhiều nhất một dấu bên trái tên, chọn theo thứ tự: dấu Compare cho tab Compare; dấu Watch (kèm số ERROR mới nếu có) cho tab bật Watch; dấu "có dòng mới"; chấm Live cho tab Live Log Space đang được xem. Dấu SHALL NOT làm đổi độ rộng tab khi xuất hiện hay mất.

#### Scenario: Watch thắng có dòng mới
- **WHEN** tab "payments-prod" bật Watch và file của nó có dòng mới trong lúc người dùng xem tab khác
- **THEN** tab "payments-prod" chỉ hiện dấu Watch, không hiện thêm dấu "có dòng mới"

### Requirement: Agent Tab theo rule 44
Một Agent Tab không được xem SHALL chỉ đọc file của Log Space trong lúc một lời gọi MCP có đích là nó đang chạy. Giữa các lời gọi, nó SHALL là Warm Tab hoặc Dormant Tab như tab của người dùng bị rời, tính vào Warm Tab Budget, và SHALL NOT giữ việc đọc hay kết nối tới Device một mình: Live Log Space chỉ còn Agent Tab không được Watch SHALL ngừng đọc khi lời gọi xong, trừ Live Log Space có Remote Command (requirement "Remote Command đọc khi tab còn mở"). Lời gọi tới một Agent Tab đang Warm hoặc Dormant SHALL đọc bù rồi mới trả về. Search, Filter, Time Range, cột, hàng đang chọn và Focus Tab của Agent Tab SHALL được giữ qua các lần đó. Agent Tab trên Log Space mà một tab đang được xem hoặc đang Watch đọc SHALL thấy các dòng mới mà không cần Watch của riêng nó.

#### Scenario: Giữa hai lời gọi
- **WHEN** agent có Agent Tab trên Live Log Space "gw-01", người dùng đang xem tab khác, không tab nào Watch "gw-01", và `gw-01` ghi 200 dòng mới sau lời gọi cuối của agent
- **THEN** số dòng đã đọc của "gw-01" không đổi cho tới lời gọi kế tiếp của agent

#### Scenario: Lời gọi kế tiếp đọc bù
- **WHEN** sau đó agent gọi `read_rows` với đích là Agent Tab đó
- **THEN** tool trả về sau khi 200 dòng mới đã được đọc, và `len` gồm cả 200 dòng đó

#### Scenario: View được giữ
- **WHEN** Agent Tab có Filter `level` hiện `ERROR` và hàng đang chọn 250, thành Dormant Tab, rồi agent gọi `get_state` với đích là nó
- **THEN** kết quả ghi Filter `level` hiện `ERROR` và hàng đang chọn 250

#### Scenario: Người dùng đang xem cùng Log Space
- **WHEN** người dùng đang xem tab "gw-01" và agent có Agent Tab trên "gw-01" không bật Watch
- **THEN** Agent Tab có mọi dòng mới của "gw-01" ngay khi chúng đến

### Requirement: Agent bật Watch
Tool `open_tab` của MCP Server SHALL nhận `watch` (mặc định tắt); với `watch` bật trên một Live Log Space, Agent Tab được mở SHALL bật Watch. Agent SHALL bật và tắt được Watch của một Agent Tab bằng một Command có đích là tab đó. Agent Tab bật Watch SHALL hiện dấu Watch và số ERROR mới như tab Watch của người dùng, SHALL tính vào giới hạn 3 tab Watch chung với tab của người dùng, và người dùng SHALL tắt được Watch của nó từ menu chuột phải của tab. Bật Watch khi đã đủ 3 SHALL trả lỗi nói đã đủ 3 tab Watch và liệt kê các tab đang Watch; `open_tab` khi đó SHALL vẫn mở Agent Tab không Watch và ghi điều đó trong kết quả. Watch của Agent Tab SHALL NOT được giữ qua lần khởi động lại. `watch` trên Static Log Space SHALL trả lỗi.

#### Scenario: Mở tab Live với Watch
- **WHEN** chưa tab nào Watch và agent gọi `open_tab` trên Live Log Space "gw-01" với `watch` bật
- **THEN** Agent Tab hiện dấu Watch, và tiếp tục đọc dòng mới của "gw-01" khi người dùng xem tab khác và không lời gọi nào đang chạy

#### Scenario: Đã đủ 3
- **WHEN** người dùng có ba tab Watch và agent gọi `open_tab` trên "gw-01" với `watch` bật
- **THEN** Agent Tab được mở không có Watch, và kết quả ghi Watch không bật vì đã đủ 3, kèm tên ba tab đang Watch

#### Scenario: Người dùng tắt Watch của agent
- **WHEN** người dùng chọn tắt Watch trong menu chuột phải của một Agent Tab đang Watch
- **THEN** dấu Watch mất, tab đó ngừng đọc khi không có lời gọi, và `get_state` với đích là nó ghi Watch tắt
