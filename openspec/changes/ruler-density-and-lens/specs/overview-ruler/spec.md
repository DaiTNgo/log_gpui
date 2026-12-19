## ADDED Requirements

### Requirement: Bốn làn của overview ruler
Overview ruler SHALL chia chiều ngang thành bốn làn, từ trái sang phải: Highlight, Level, Match, Marker. Làn Level SHALL vẽ Error màu đỏ và Warn màu vàng. Làn Match SHALL vẽ màu accent. Làn Highlight SHALL vẽ màu xám trung tính, và làn Marker SHALL vẽ màu trung tính của chữ; hai làn này SHALL NOT dùng màu của Highlight Rule hay của Marker. Ruler SHALL NOT vẽ Bookmark, Text Highlight hay Value Color.

#### Scenario: Đủ bốn làn
- **WHEN** Log Space có lỗi, một rule được ghim, Search đang có Match và một dòng có Marker
- **THEN** ruler có vạch ở cả bốn làn, mỗi làn ở cột riêng của nó

#### Scenario: Màu của người dùng không lên ruler
- **WHEN** rule được ghim màu tím và Marker màu hồng
- **THEN** vạch Highlight trên ruler màu xám và vạch Marker màu trung tính

#### Scenario: Bookmark không lên ruler
- **WHEN** Log Space có Bookmark
- **THEN** ruler không có vạch nào cho Bookmark

### Requirement: Cường độ thay vì có hoặc không
Mỗi vạch của làn Highlight, Level và Match SHALL đậm theo số dòng của đoạn mà vạch đại diện, so với đoạn có nhiều dòng nhất của cùng làn. Đoạn có ít nhất một dòng SHALL luôn thấy được, với độ đậm tối thiểu. Đoạn không có dòng nào SHALL để trống. Trong làn Level, màu của đoạn SHALL là đỏ khi số Error bằng hoặc nhiều hơn số Warn, vàng trong trường hợp còn lại.

#### Scenario: Cụm lỗi nổi lên
- **WHEN** một đoạn có 400 lỗi và các đoạn khác mỗi đoạn có 1 lỗi
- **THEN** vạch của đoạn đó đậm rõ hơn hẳn các vạch còn lại, và các vạch còn lại vẫn thấy được

#### Scenario: Đoạn không có gì
- **WHEN** một đoạn không có Error và không có Warn
- **THEN** làn Level để trống ở đoạn đó

#### Scenario: Đoạn có cả Error và Warn
- **WHEN** một đoạn có 3 Error và 10 Warn
- **THEN** vạch Level của đoạn đó màu vàng

### Requirement: Số đoạn theo chiều cao ruler
Số đoạn của ruler SHALL theo chiều cao của nó, một đoạn cho mỗi 2 px, và SHALL đổi khi chiều cao đổi. Số đoạn SHALL NOT là một hằng số cố định, và SHALL NOT phụ thuộc số dòng của file.

#### Scenario: Cửa sổ cao hơn
- **WHEN** chiều cao ruler tăng từ 360 px lên 720 px
- **THEN** số đoạn tăng từ 180 lên 360 và mỗi đoạn đại diện cho số dòng ít hơn

#### Scenario: File lớn
- **WHEN** ruler cao 360 px và file có 5 triệu dòng
- **THEN** ruler có 180 đoạn, mỗi đoạn khoảng 28 nghìn dòng

### Requirement: Ruler theo cùng tập dòng với view
Cả ba làn Highlight, Level và Match SHALL đếm trên cùng tập dòng đang qua Filter, và SHALL đổi khi Filter đổi.

#### Scenario: Filter theo module
- **WHEN** người dùng lọc còn module `payment`
- **THEN** làn Level chỉ có các lỗi của `payment`, cùng tập dòng với Match

#### Scenario: Gỡ Filter
- **WHEN** người dùng gỡ Filter
- **THEN** làn Level trở lại tính trên mọi dòng của file

### Requirement: Số lỗi và cảnh báo ở thanh trạng thái theo Filter
Số Error và số Warn ở thanh trạng thái SHALL đếm trên cùng tập dòng đang qua Filter như ruler, để lọc một module thì thấy ngay module đó có bao nhiêu lỗi. Khi không có Filter, chúng SHALL là số của mọi dòng. Bấm vào số lỗi hay số cảnh báo SHALL nhảy tới lỗi hay cảnh báo kế tiếp trong tập dòng đó, không nhảy tới dòng nằm ngoài Filter. Ruler và Ruler Lens (làn Level, dòng lỗi đầu tiên) SHALL theo cùng tập dòng.

#### Scenario: Lọc khoảng giờ
- **WHEN** file có ba lỗi và hai cảnh báo, và Filter chỉ cho qua một khoảng giờ chứa hai lỗi và một cảnh báo
- **THEN** thanh trạng thái hiện 2 lỗi và 1 cảnh báo

#### Scenario: Nhảy trong Filter
- **WHEN** Filter chỉ cho qua các dòng 5 đến 7 và dòng 4 là một lỗi nằm ngoài Filter
- **THEN** bấm số lỗi tới dòng 5, rồi dòng lỗi kế tiếp trong Filter, không tới dòng 4

#### Scenario: Ruler Lens
- **WHEN** Filter đang bật và Lens hiện một vùng có lỗi ngoài Filter và lỗi trong Filter
- **THEN** giờ lỗi đầu tiên và làn Level của Lens chỉ tính lỗi trong Filter

### Requirement: Làn Highlight chỉ hiện rule được ghim
Mỗi Highlight Rule SHALL có một lựa chọn "Hiện trên ruler", mặc định tắt. Làn Highlight SHALL chỉ tính các rule đang bật và đã ghim. Tối đa ba rule được ghim cùng lúc; khi đã đủ ba, hệ thống SHALL từ chối ghim rule thứ tư và nói lý do. Trên một dòng khớp nhiều rule, rule cao hơn trong danh sách SHALL thắng, như khi tô dòng. Việc ghim SHALL được giữ qua các lần khởi động cùng danh sách rule của Log Space.

#### Scenario: Mặc định không có làn Highlight
- **WHEN** Log Space có mười rule và không rule nào được ghim
- **THEN** làn Highlight để trống

#### Scenario: Ghim một rule
- **WHEN** người dùng ghim rule `module = payment`
- **THEN** làn Highlight hiện cường độ số dòng khớp `payment` theo từng đoạn

#### Scenario: Ghim quá ba
- **WHEN** ba rule đã được ghim và người dùng ghim rule thứ tư
- **THEN** rule thứ tư không được ghim và có thông báo giới hạn ba rule

#### Scenario: Rule được ghim đang tắt
- **WHEN** một rule được ghim bị tắt
- **THEN** làn Highlight không còn tính rule đó, và ghim của nó được giữ cho khi bật lại

### Requirement: Làn Match chỉ khi có Search
Làn Match SHALL chỉ có vạch khi Search đang có Match. Khi không có Search hoặc Search không có Match, làn Match SHALL để trống.

#### Scenario: Không Search
- **WHEN** ô Search trống
- **THEN** làn Match để trống

#### Scenario: Search có Match
- **WHEN** người dùng tìm `timeout` và có Match trong ba đoạn
- **THEN** làn Match có vạch ở ba đoạn đó, đậm theo số Match

### Requirement: Vạch Marker
Làn Marker SHALL có một vạch cho mỗi dòng có Marker. Vạch SHALL luôn đủ đậm để thấy, SHALL cao tối thiểu 2 px và SHALL vẽ trên cùng các làn khác. Các Marker rơi vào cùng một vị trí pixel SHALL gộp thành một vạch.

#### Scenario: Marker trong vùng nhiều lỗi
- **WHEN** một Marker nằm trong đoạn có rất nhiều lỗi
- **THEN** vạch Marker vẫn thấy rõ, không bị làn Level che

#### Scenario: Hai Marker gần nhau
- **WHEN** hai dòng có Marker cách nhau ít hơn một pixel của ruler
- **THEN** ruler vẽ một vạch cho cả hai

### Requirement: Bấm trên ruler
Bấm trên ruler SHALL cuộn Main View tới vị trí tương ứng với điểm bấm, như bấm trên track của scroll bar. Khi điểm bấm cách một vạch Marker không quá 3 px, bấm SHALL cuộn tới dòng của Marker gần nhất thay vì vị trí tương ứng. Kéo thumb SHALL giữ nguyên hành vi hiện tại.

#### Scenario: Bấm vào chỗ trống
- **WHEN** người dùng bấm ở 40% chiều cao ruler, không gần Marker nào
- **THEN** Main View cuộn tới khoảng 40% số dòng

#### Scenario: Bấm sát vạch Marker
- **WHEN** người dùng bấm cách một vạch Marker 2 px
- **THEN** Main View cuộn tới dòng của Marker đó

### Requirement: Chỉ vẽ lại làn đã đổi
Khi một batch Live tới, Search đổi Match, Filter đổi hoặc rule đổi, ruler SHALL chỉ dựng lại các làn có dữ liệu đã đổi. Một làn có dữ liệu không đổi SHALL NOT dựng lại. Số phần tử ruler dựng ra SHALL bị chặn theo số đoạn, không theo số dòng.

#### Scenario: Batch Live không đổi vạch nào
- **WHEN** một batch Live tới mà không đoạn nào đổi độ đậm
- **THEN** ruler không dựng lại làn nào

#### Scenario: Search đổi
- **WHEN** người dùng gõ thêm một chữ vào Search
- **THEN** chỉ làn Match dựng lại

#### Scenario: Số phần tử bị chặn
- **WHEN** file có 5 triệu dòng và ruler cao 360 px
- **THEN** số vạch ruler dựng ra không vượt quá 180 mỗi làn
