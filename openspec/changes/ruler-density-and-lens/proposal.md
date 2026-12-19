## Why

Overview ruler hiện chỉ có hai trạng thái cho mỗi đoạn: có hoặc không. Với log hàng triệu dòng, mỗi đoạn (72 đoạn cho Error/Warn, 144 cho Match) đại diện cho hàng chục nghìn dòng, nên chỉ cần một dòng lỗi là cả đoạn đỏ và gần như cả ruler thành một cột liền, không còn chỉ ra chỗ nào đáng xem. Ruler cũng chưa vẽ Marker dù `text-marker` đã yêu cầu, và chưa có Highlight Rule dù đó là thứ người dùng tô để quét nhanh.

Mục tiêu là **review nhanh**: nhìn ruler biết nên rê vào đâu, rê vào thì thấy ngay có đáng nhảy không, rồi bấm nhảy. Không phải thống kê hay phân tích log.

## What Changes

- **Ruler vẽ theo cường độ** thay vì có/không: độ đậm của mỗi vạch theo số dòng trong đoạn, tương đối so với đoạn đậm nhất. Số đoạn theo chiều cao ruler (khoảng một đoạn mỗi 2 px), không còn cố định 72 và 144.
- **Bốn làn** trong 14 px: Highlight, Level (Error/Warn), Match, Marker.
  - Level và Match giữ màu cố định (đỏ, vàng, xanh accent).
  - **Highlight và Marker vẽ trung tính** trên ruler (xám đậm nhạt; vạch mảnh), vì màu của người dùng có thể nhiều đến hàng chục và không trộn được trong vài pixel.
- **Làn Highlight chỉ hiện các Highlight Rule được ghim** (tối đa ba), mặc định không rule nào. "Mọi rule" làm làn kín 100% khi mỗi module một rule.
- **Level theo Filter**, cùng tập dòng với Match và Highlight.
- **Kính lúp (hover)**: rê chuột lên ruler hiện một khung phóng to vùng quanh con trỏ, chỉ có hình và nhãn giờ (hoặc số dòng khi log không có giờ). Không có số lượng, không có chú giải.
  - **Chế độ rộng**: bản phóng to của đúng bốn làn, cùng thứ tự, cùng màu với ruler.
  - **Chế độ hẹp** (vài trăm dòng): từng dòng một pixel như Main View thu nhỏ: nền theo màu Highlight Rule, vạch level bên trái, chấm Marker bên phải. Ở đây màu thật của người dùng mới hiện.
  - Bấm nhảy tới đầu đoạn nhỏ dưới con trỏ trong kính lúp.
- **Marker lên ruler** như `text-marker` đã yêu cầu, nhưng vạch trung tính thay vì màu của Marker (sửa yêu cầu cũ); bấm sát vạch vẫn cuộn tới dòng Marker.

**Ngoài phạm vi:**
- Bookmark trên ruler và trong kính lúp: đã có tab riêng.
- Text Highlight và Value Color trên ruler.
- Mọi con số (số lỗi, số dòng theo rule), chú giải màu, gom nhóm thông điệp, biểu đồ mật độ theo giờ: thuộc phân tích, không thuộc review nhanh.
- Minimap hình chữ và kính lúp ghim cố định: kính lúp chỉ hiện khi rê chuột.
- Làm lại thumb scroll: vẫn nằm đè trong suốt lên ruler như hiện nay.

## Capabilities

### New Capabilities

- `overview-ruler`: các làn, cường độ, số đoạn theo chiều cao, rule được ghim, theo Filter, và cách bấm.
- `ruler-lens`: kính lúp khi rê chuột lên ruler, hai chế độ, nội dung và hành vi nhảy.

### Modified Capabilities

- `text-marker`: yêu cầu "Không có danh sách Marker" nói ruler "hiện một vạch màu cho mỗi dòng có Marker"; đổi thành vạch trung tính trên ruler, màu thật chỉ trong kính lúp chế độ hẹp.

## Impact

- `crates/log_nsh/src/grid.rs`: `ruler()`, `bucket_mark`, hằng `RULER_*`; làn và cường độ; đoạn theo chiều cao.
- `crates/log_nsh/src/file.rs`, `state.rs`: `Bucket`, `Stats`, `RULER_BUCKETS`; mảng đếm mịn hơn, Level theo Filter.
- `crates/log_nsh/src/search.rs`: `marks()` và `MATCH_BUCKETS` trả số đếm thay vì `bool`.
- `crates/log_nsh/src/filter_hl.rs`: dùng lại mảng byte của `paint` (rule thắng của từng dòng) để cộng dồn theo đoạn; cờ ghim của rule.
- `crates/log_nsh/src/kit.rs`: `RULER_W`, bảng màu làn, thành phần kính lúp.
- `crates/log_core/src/marker.rs`, `crates/log_nsh/src/marks.rs`: đếm Marker theo đoạn.
- `crates/log_nsh/tests/ruler_cost.rs`, `ruler_redraws.rs`: cập nhật; test mới cho kính lúp.
- `CONTEXT.md`: thêm thuật ngữ **Ruler Lens**; sửa quy tắc 31 (Marker trên ruler).
- Chi phí: đa số dữ liệu đã có (`LineMeta.level`, byte của `paint`, `RowSet` của Search, Marker lưu theo dòng). Chưa có số đo cho lượt `paint` ở 5 triệu dòng; xem Open Questions trong `design.md`.
