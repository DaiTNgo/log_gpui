## ADDED Requirements

### Requirement: Kính lúp hiện khi rê chuột lên ruler
Rê chuột lên overview ruler SHALL hiện Ruler Lens ở bên trái con trỏ, phóng to vùng quanh vị trí con trỏ, kèm một dải sáng trên ruler cho biết vùng đang phóng. Lens SHALL ẩn khi chuột rời ruler. Lens SHALL không nhận chuột và SHALL NOT có nút hay vùng bấm riêng. Lens SHALL ẩn khi người dùng đang kéo thumb. Lens SHALL NOT chiếm chỗ cố định trong bố cục.

#### Scenario: Rê chuột vào
- **WHEN** người dùng rê chuột tới 40% chiều cao ruler
- **THEN** Lens hiện bên trái con trỏ, và ruler có dải sáng quanh vị trí đó

#### Scenario: Chuột rời đi
- **WHEN** chuột rời ruler
- **THEN** Lens và dải sáng ẩn

#### Scenario: Kéo thumb
- **WHEN** người dùng đang kéo thumb scroll trên ruler
- **THEN** Lens không hiện

### Requirement: Lens chỉ có hình và hai nhãn vị trí
Lens SHALL chỉ chứa hình và hai nhãn vị trí, cả hai là một thời điểm, không phải số lượng: (1) giờ của dòng tại con trỏ, hoặc số dòng khi log không có giờ; (2) giờ của dòng Error đầu tiên trong cửa sổ đang phóng, hoặc số dòng khi log không có giờ, chỉ khi cửa sổ có Error, kèm chấm màu Error. Dòng lỗi đầu tiên là dòng gần nguyên nhân nhất khi debug, nên Lens SHALL cho biết nó ở đâu. Lens SHALL NOT có số lượng (số lỗi, số dòng, số Match), SHALL NOT có chú giải màu, và SHALL NOT có chữ nào của dòng log.

#### Scenario: Log có giờ
- **WHEN** Lens hiện tại dòng có giờ 10:12:03
- **THEN** nhãn vị trí là 10:12:03 và Lens không có con số nào khác ngoài giờ của lỗi đầu tiên (nếu có)

#### Scenario: Log không có giờ
- **WHEN** log không có timestamp
- **THEN** nhãn là số dòng tại con trỏ

#### Scenario: Cửa sổ có Error
- **WHEN** cửa sổ có nhiều dòng Error, dòng đầu tiên lúc 10:12:03
- **THEN** Lens hiện 10:12:03 kèm chấm Error, và không hiện số lượng Error

#### Scenario: Cửa sổ không có Error
- **WHEN** cửa sổ chỉ có Warn hoặc dòng thường
- **THEN** Lens không hiện nhãn lỗi

### Requirement: Chế độ rộng
Khi cửa sổ phóng có nhiều hơn 300 dòng, Lens SHALL ở chế độ rộng: bản phóng to của bốn làn ruler, cùng thứ tự và cùng màu, mỗi vạch ngang là một đoạn nhỏ của cửa sổ với độ dài theo cường độ. Chế độ rộng SHALL dùng màu trung tính cho Highlight và Marker như ruler. Chế độ rộng SHALL NOT đọc nội dung chữ của dòng nào.

#### Scenario: Cùng ngôn ngữ với ruler
- **WHEN** Lens ở chế độ rộng
- **THEN** bốn làn xếp cùng thứ tự và Level đỏ vàng như ruler

#### Scenario: Không đọc dòng
- **WHEN** Lens rộng hiện trên file 5 triệu dòng
- **THEN** không có dòng nào được đọc hay parse để dựng Lens

### Requirement: Chế độ hẹp
Khi cửa sổ phóng có từ 300 dòng trở xuống, Lens SHALL ở chế độ hẹp: mỗi dòng một hàng pixel, vẽ như Main View thu nhỏ. Nền của hàng SHALL theo màu Highlight Rule thắng của dòng, vạch level SHALL ở mép trái, chấm Marker SHALL ở mép phải theo màu của Marker, và dòng có Match SHALL có chấm Match. Ở chế độ này màu của người dùng SHALL được hiện đúng như Main View. Chế độ hẹp SHALL chỉ đọc các dòng trong cửa sổ.

#### Scenario: Dòng được rule tô
- **WHEN** một dòng trong cửa sổ khớp rule màu tím
- **THEN** hàng pixel của dòng đó có nền tím

#### Scenario: Nhiều module nhiều màu
- **WHEN** các dòng trong cửa sổ thuộc nhiều module, mỗi module một rule màu riêng
- **THEN** mỗi hàng có màu rule của dòng đó, giống Main View

#### Scenario: Chỉ đọc cửa sổ
- **WHEN** Lens hẹp hiện trên file 5 triệu dòng
- **THEN** chỉ các dòng trong cửa sổ phóng được đọc

### Requirement: Phóng to và thu nhỏ cửa sổ
Giữ phím ⌥ và cuộn chuột trên ruler SHALL phóng to hoặc thu nhỏ cửa sổ của Lens, và SHALL chuyển giữa chế độ rộng và hẹp theo kích thước cửa sổ. Cuộn chuột không giữ phím phụ trên ruler SHALL vẫn cuộn Main View như trước. Cửa sổ mặc định khi mới rê chuột vào SHALL là chế độ rộng.

#### Scenario: Phóng tới chế độ hẹp
- **WHEN** người dùng giữ ⌥ và cuộn để thu cửa sổ xuống còn 200 dòng
- **THEN** Lens chuyển sang chế độ hẹp

#### Scenario: Cuộn thường
- **WHEN** người dùng cuộn chuột trên ruler không giữ phím phụ
- **THEN** Main View cuộn và cửa sổ của Lens không đổi

### Requirement: Bấm trong lúc Lens hiện
Khi Lens đang hiện, bấm SHALL cuộn Main View tới đầu của đoạn nhỏ dưới con trỏ ở chế độ rộng, hoặc tới đúng dòng dưới con trỏ ở chế độ hẹp. Quy tắc bấm sát vạch Marker của overview ruler SHALL được áp dụng trước.

#### Scenario: Nhảy chính xác ở chế độ rộng
- **WHEN** Lens rộng đang hiện và người dùng bấm
- **THEN** Main View cuộn tới đầu đoạn nhỏ dưới con trỏ, chính xác hơn một pixel của ruler

#### Scenario: Nhảy tới dòng ở chế độ hẹp
- **WHEN** Lens hẹp đang hiện và người dùng bấm vào hàng của dòng 412003
- **THEN** Main View cuộn tới dòng 412003

#### Scenario: Marker thắng
- **WHEN** con trỏ cách vạch Marker 2 px và người dùng bấm
- **THEN** Main View cuộn tới dòng Marker, không tới đoạn nhỏ dưới con trỏ

### Requirement: Lens không nhấp nháy khi rê nhanh
Khi chuột di chuyển trên ruler, Lens SHALL giữ hình của lần tính trước cho tới khi hình mới sẵn sàng, rồi mới thay. Việc tính cho một vị trí SHALL bị hủy khi chuột đã sang vị trí khác. Lens SHALL NOT hiện trống ở giữa hai lần tính.

#### Scenario: Rê nhanh
- **WHEN** người dùng rê chuột nhanh từ 10% xuống 90% chiều cao ruler
- **THEN** Lens luôn có một hình, không có khung trống, và chỉ vị trí cuối cùng được tính xong

#### Scenario: Tính bị hủy
- **WHEN** chuột rời khỏi vị trí đang được tính trước khi tính xong
- **THEN** kết quả của vị trí cũ không được hiện
