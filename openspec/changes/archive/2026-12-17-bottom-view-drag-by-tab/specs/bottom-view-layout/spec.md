## MODIFIED Requirements

### Requirement: Icon và menu chỗ đặt
Nhóm đang mở của mỗi cột SHALL có đúng một icon chỗ đặt trong khung của nó trên hàng tab. Bấm icon SHALL mở menu gồm "Split Left", "Split Right", "Move to ▸" (mỗi cột khác một mục, gọi theo tên các nhóm trong cột đó) và "Open in new window". "Split Left" và "Split Right" SHALL đưa nhóm vào một cột mới ngay bên trái hoặc bên phải cột hiện tại của nó, và SHALL mờ đi khi nhóm đứng một mình trong cột. "Move to ▸" SHALL không có khi chỉ có một cột. Bấm icon SHALL NOT tự đổi kích thước hay chỗ của nhóm. Kéo trên icon chỗ đặt SHALL NOT kéo nhóm. Menu chuột phải trên một tab của Bottom View SHALL có cùng các mục. Với nhóm có nhiều tab (Focus Tab, Bookmarks), menu SHALL tác động lên cả nhóm. Nhóm ở Window SHALL để lại một chip ở cuối hàng tab của cột thứ nhất; bấm chip SHALL đưa nhóm về cuối cột thứ nhất.

#### Scenario: Mở menu trong một cột
- **WHEN** chỉ có một cột, Inspector đang mở, người dùng bấm icon chỗ đặt
- **THEN** menu có "Split Left", "Split Right" và "Open in new window", không có "Move to ▸"

#### Scenario: Split Right
- **WHEN** chỉ có một cột `[Focus, Bookmarks, Inspector]`, người dùng chọn "Split Right" cho Inspector
- **THEN** Bottom View có hai cột `[Focus, Bookmarks] [Inspector]`

#### Scenario: Move to một cột khác
- **WHEN** các cột là `[Focus] [Bookmarks] [Inspector]`, người dùng chọn "Move to ▸ Bookmarks" cho Inspector
- **THEN** các cột là `[Focus] [Bookmarks, Inspector]`

#### Scenario: Split mờ khi đứng một mình
- **WHEN** Inspector đứng một mình trong cột thứ hai và người dùng mở menu chỗ đặt của nó
- **THEN** "Split Left" và "Split Right" mờ đi, "Move to ▸" có cột thứ nhất

#### Scenario: Open in new window
- **WHEN** người dùng chọn "Open in new window" cho Terminal
- **THEN** Terminal mở trong một cửa sổ riêng, và hàng tab của cột thứ nhất có chip để đưa nó về

#### Scenario: Bấm icon không đổi gì
- **WHEN** người dùng bấm icon chỗ đặt rồi nhấn Esc
- **THEN** kích thước và chỗ của mọi nhóm như trước

#### Scenario: Icon chỗ đặt không kéo
- **WHEN** người dùng nhấn trên icon chỗ đặt của Inspector rồi kéo tới dải mép phải và thả
- **THEN** không có proxy, không có lớp phủ, và bố cục giữ nguyên

### Requirement: Kéo thả một phần
Mỗi tab của một nhóm trên hàng tab của một cột (từng Focus Tab, từng danh sách Bookmarks, tab Terminal, tab Inspector) SHALL là tay nắm kéo của cả nhóm đó. Bấm thả nhanh trên tab SHALL vẫn mở tab đó; chuột phải SHALL vẫn mở menu; nhấp đúp SHALL vẫn đổi tên như bình thường. Kéo trên nút × của tab, nút `+` hay các nút hành động khác của nhóm SHALL NOT kéo nhóm. Với chuột và trackpad, nhấn rồi di chuyển SHALL bắt đầu kéo ngay, không cần giữ trước.

Nhấn giữ một tab khoảng 350ms mà chưa di chuyển SHALL cầm nhóm lên: Bottom View SHALL hiện ngay nhãn tên nhóm (proxy) với góc trên trái tại con trỏ, SHALL làm mờ các tab của nhóm, và SHALL hiện mờ hai dải mép (viền đứt, không nhãn) của mọi cột. Khi con trỏ bắt đầu di chuyển, nhãn SHALL tiếp tục đi theo con trỏ mà không nhảy chỗ. Nhả chuột khi chưa di chuyển SHALL tắt nhãn và các dải mép, SHALL NOT mở tab và SHALL NOT đổi bố cục.

Trong suốt khi cầm hoặc kéo, con trỏ trên Bottom View SHALL có dạng bàn tay nắm, các dải mép mờ SHALL vẫn hiện, Bottom View SHALL hiển thị nhãn tên nhóm đi theo con trỏ, và SHALL báo trước chỗ nhóm sẽ rơi nếu thả tại vị trí hiện tại. Bottom View SHALL NOT đổi cột, thứ tự hay độ rộng thật của bất kỳ nhóm nào trước khi thả. Các vùng thả:
- Trên hàng tab của cột đang chứa nhóm: khi con trỏ vượt qua tâm (50% độ rộng) của một khung nhóm khác, các khung SHALL trượt ngay sang vị trí sẽ có sau khi đổi thứ tự, không có lớp phủ; thả SHALL đổi thứ tự như thế.
- Trên hàng tab của một cột khác: Bottom View SHALL hiển thị lớp phủ viền accent trùm cột đó với nhãn "Join tabs", cùng một vạch chèn trên hàng tab ở chỗ nhóm sẽ vào (trước khung đầu tiên có tâm nằm bên phải con trỏ). Thả SHALL đưa nhóm vào cột đó ở chỗ ấy.
- Ở dải mép trái hoặc phải trong thân của bất kỳ cột nào: Bottom View SHALL hiển thị lớp phủ trùm nửa cột phía đó với nhãn "Split left" hoặc "Split right", vẽ đè lên dải mờ. Thả SHALL tạo một cột mới chứa nhóm, ngay bên trái hoặc bên phải cột đó, và các cột SHALL chia lại độ rộng.
- Ở phần giữa thân cột, hoặc khi thả xuống không đổi gì (ví dụ nhóm đứng một mình được thả vào mép giáp với chính cột của nó): SHALL NOT có lớp phủ, và thả SHALL NOT đổi bố cục.

Lớp phủ SHALL chỉ hiện theo con trỏ trong lúc kéo, SHALL đổi ngay khi con trỏ sang vùng khác, và SHALL tắt khi con trỏ rời Bottom View. Thả chuột SHALL chốt đúng điều đang được báo trước và lưu xuống cấu hình. Nhấn `Esc` (hoặc khi hệ thống hủy thao tác chạm) trong lúc đang cầm hoặc kéo SHALL tắt nhãn, lớp phủ và các dải mép, trả các khung về chỗ cũ, và giữ nguyên bố cục như trước lúc bắt đầu.

#### Scenario: Kéo trên tab dời cả nhóm
- **WHEN** chỉ có một cột `[Focus, Bookmarks, Inspector]` với hai Focus Tab, người dùng kéo tab "Focus 2" tới dải mép phải rồi thả
- **THEN** các cột là `[Bookmarks, Inspector] [Focus]`, và cả hai Focus Tab ở cột mới

#### Scenario: Bấm nhanh trên tab vẫn mở tab
- **WHEN** Inspector đang mở, người dùng bấm nhanh tab "Bookmarks" mà không di chuyển
- **THEN** Bookmarks mở, không có proxy, không có lớp phủ, bố cục không đổi

#### Scenario: Nút × không kéo
- **WHEN** người dùng nhấn trên nút × của một Focus Tab rồi kéo tới dải mép phải và thả
- **THEN** không có lớp phủ, Focus Tab không bị đóng, và bố cục giữ nguyên

#### Scenario: Long press hiện proxy ngay
- **WHEN** người dùng nhấn giữ tab "Inspector" khoảng 350ms mà không di chuyển
- **THEN** nhãn "Inspector" hiện tại con trỏ, tab Inspector mờ đi, hai dải mép của mọi cột hiện mờ, và bố cục chưa đổi

#### Scenario: Long press rồi nhả không đổi gì
- **WHEN** người dùng nhấn giữ tab "Bookmarks" cho tới khi nhãn hiện, rồi nhả chuột mà không di chuyển
- **THEN** nhãn và các dải mép tắt, tab Bookmarks không mở, và bố cục giữ nguyên

#### Scenario: Các khung trượt báo trước thứ tự mới trong cột
- **WHEN** một cột có `[Focus] [Bookmarks] [Inspector]` và người dùng kéo tab "Bookmarks" sang trái vượt qua tâm khung Focus (chưa thả chuột)
- **THEN** khung Bookmarks hiện ở chỗ của Focus, khung Focus trượt sang phải, và thứ tự lưu chưa đổi; sau khi thả, thứ tự thành `[Bookmarks] [Focus] [Inspector]`

#### Scenario: Tách thành cột mới ở mép phải
- **WHEN** chỉ có một cột `[Focus, Bookmarks, Inspector]`, người dùng kéo tab "Inspector" tới dải mép phải trong thân (đang giữ chuột)
- **THEN** lớp phủ "Split right" trùm nửa phải của cột trong khi Inspector vẫn ở cột cũ; sau khi thả, các cột là `[Focus, Bookmarks] [Inspector]` với độ rộng chia đều

#### Scenario: Thả vào hàng tab của cột khác thì nằm ở cột đó
- **WHEN** các cột là `[Focus] [Bookmarks, Inspector]`, người dùng kéo tab "Bookmarks" lên hàng tab của cột thứ nhất, bên phải khung Focus
- **THEN** lớp phủ "Join tabs" trùm cột thứ nhất và có vạch chèn sau khung Focus; sau khi thả, các cột là `[Focus, Bookmarks] [Inspector]`

#### Scenario: Tách cạnh một cột ở giữa
- **WHEN** các cột là `[Focus] [Bookmarks] [Inspector]` và người dùng thả Focus ở dải mép phải của cột Bookmarks
- **THEN** các cột là `[Bookmarks] [Focus] [Inspector]`

#### Scenario: Giữa thân cột không đổi gì
- **WHEN** người dùng kéo tab "Inspector" vào giữa thân một cột rồi thả
- **THEN** không có lớp phủ trong lúc con trỏ ở đó (chỉ có các dải mép mờ), và sau khi thả bố cục giữ nguyên

#### Scenario: Nhấn Esc hủy khi đang kéo
- **WHEN** người dùng kéo tab "Inspector" tới dải mép phải (lớp phủ đang hiện) rồi nhấn `Esc` trước khi thả chuột
- **THEN** nhãn, lớp phủ và các dải mép tắt, cú kéo kết thúc, và Inspector vẫn ở cột cũ, bố cục không đổi

#### Scenario: Cú kéo không bị ngắt khi báo trước
- **WHEN** người dùng kéo tab của một nhóm lần lượt qua hàng tab, dải mép trái, giữa thân và dải mép phải mà không nhả chuột
- **THEN** cú kéo vẫn tiếp tục suốt quá trình (nhãn tên nhóm vẫn theo con trỏ), và khi thả thì bố cục đổi đúng như lớp phủ cuối cùng báo trước
