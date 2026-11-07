## REMOVED Requirements

### Requirement: Làn dưới Time Histogram
**Reason**: Mỗi ô của làn chỉ có hai thông tin là "có dòng" và level cao nhất. Với log bận, làn nào cũng thành một vạch liền, nên không thấy cú bùng hay quãng im lặng nào, và service chết câm trông như service khoẻ.
**Migration**: Không có gì thay thế. Time Histogram vẫn hiện như cũ và lấy lại phần lề trái. Muốn xem riêng một service thì dùng Filter trên cột của nó (MODULE, Field Column hoặc Log Name Column).

### Requirement: Lane By
**Reason**: Bỏ cùng dải Swimlane.
**Migration**: Lane By đã lưu trong session (`lane_by`, `file_lane_by`) bị bỏ qua khi đọc. Không cần làm gì.

### Requirement: Lane By mặc định
**Reason**: Với một file nhiều service, mặc định là "Không chia", nên dải trống. Đây là trường hợp dùng chính.
**Migration**: Không có.

### Requirement: Giới hạn số làn
**Reason**: 8 làn nhiều dòng nhất là 8 service ồn nhất. Khi có khoảng 100 service, phần còn lại dồn vào "Other", làn này lúc nào cũng có dòng và có lỗi.
**Migration**: Không có. Một cách nhìn theo service cho nhiều service (ví dụ một bảng nghi phạm) sẽ được đề xuất trong change khác.

### Requirement: Dòng không có giá trị
**Reason**: Bỏ cùng dải Swimlane.
**Migration**: Không có.

### Requirement: Tương tác với làn
**Reason**: Bỏ cùng dải Swimlane.
**Migration**: Muốn lọc theo một giá trị thì tích nó trong sidebar Filter. Muốn nhảy tới một thời điểm thì bấm vào Time Histogram.

### Requirement: Làn theo Live và Filter
**Reason**: Bỏ cùng dải Swimlane. Lượt đếm của histogram, cả khi cộng dồn lúc Live, không còn đếm theo làn.
**Migration**: Không có.
