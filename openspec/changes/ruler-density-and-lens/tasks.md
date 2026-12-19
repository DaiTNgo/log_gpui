## 1. Đo trước khi làm

- [x] 1.1 Viết probe (test `#[ignore]`, chạy tay như `ruler_cost`) đo lượt `filter_hl::paint` ở 1M và 5M dòng, hai trường hợp: 20 rule theo cột (mỗi module một rule) và 5 rule Search Expression; ghi số vào `design.md` (Open Questions)
- [x] 1.2 Đọc `filter_hl.rs` và `live/` để biết `paint` có mở rộng theo dòng Live thêm vào hay chạy lại từ đầu; ghi kết luận vào `design.md`
- [x] 1.3 Liệt kê mọi chỗ đọc `Stats.buckets`, `RULER_BUCKETS`, `MATCH_BUCKETS`, `search::marks`, `bucket_mark` để biết cái gì đổi theo

## 2. Nguồn dữ liệu của các làn

- [x] 2.1 Hàm cộng dồn Level theo đoạn: nhận số đoạn, trả số Error và Warn mỗi đoạn, đọc `LineMeta.level` trên các dòng của view (theo Filter); test với view đã lọc và chưa lọc
- [x] 2.2 Đổi `search::marks` để trả số Match mỗi đoạn (`partition_point(z) - partition_point(a)`) với số đoạn tham số, thay `Vec<bool>`; sửa `Matches.marks` và chỗ dùng
- [x] 2.3 Hàm cộng dồn Marker: vị trí đoạn của từng dòng có Marker, gộp các Marker cùng một đoạn
- [x] 2.4 Hàm cộng dồn Highlight từ byte của `paint`: chỉ đếm dòng có rule thắng nằm trong tập rule được ghim và đang bật
- [x] 2.5 Lưu kết quả cộng dồn theo (làn, số đoạn); vô hiệu khi mảng nguồn đổi (Filter, Search, rule, dòng Live) hoặc số đoạn đổi
- [x] 2.6 Test: bốn nguồn cho cùng tập dòng khi Filter đổi

## 3. Ghim Highlight Rule lên ruler

- [x] 3.1 Thêm cờ ghim vào `Rule` (mặc định false), giữ cùng cờ bật/tắt qua các lần khởi động và theo Highlight Template; trạng thái cũ vẫn đọc được
- [x] 3.2 Giới hạn ba rule được ghim; ghim rule thứ tư bị từ chối kèm thông báo lý do
- [x] 3.3 Thêm biểu tượng ghim vào hàng rule trong `hl_ui.rs`, có tooltip; tắt rule thì giữ cờ ghim
- [x] 3.4 Test: ghim, quá ba, tắt rồi bật lại, khởi động lại

## 4. Ruler bốn làn

- [x] 4.1 Hàm thuần `intensity`: số dòng, số dòng lớn nhất của làn, trả một trong 6 nấc, nấc thấp nhất vẫn thấy được; test các biên (0 dòng, 1 dòng, bằng tối đa)
- [x] 4.2 Số đoạn theo chiều cao ruler (một đoạn mỗi 2 px) thay cho `RULER_BUCKETS` và `MATCH_BUCKETS`; đổi khi chiều cao đổi
- [x] 4.3 Bố cục bốn làn trong `size::RULER_W` (Highlight, Level, Match, Marker); hằng số hình học ở `ruler.rs` (module thuần dùng chung với Lens), màu là token `pal::` có sẵn; Highlight xám, Marker màu chữ của theme
- [x] 4.4 Vẽ Level (đỏ khi Error >= Warn, ngược lại vàng) và Match theo cường độ trong `grid::ruler`; bỏ `bucket_mark`
- [x] 4.5 Vẽ làn Highlight từ 2.4 (xám) và làn Marker (vạch tối thiểu 2 px, đủ đậm, trên cùng)
- [x] 4.6 Mỗi làn dựng riêng và chỉ dựng lại khi dữ liệu làn đó đổi; kiểm tra bằng `probe::ruler_marks` và `probe::ruler_matches`
- [ ] 4.7 Bấm trên ruler: cuộn tới vị trí tương ứng; cách vạch Marker không quá 3 px thì cuộn tới dòng Marker gần nhất; kéo thumb giữ nguyên
- [x] 4.8 Cập nhật `tests/ruler_cost.rs` và `tests/ruler_redraws.rs` cho cường độ và số đoạn mới
- [ ] 4.9 Test theo từng scenario của `overview-ruler` (cụm lỗi nổi lên, đoạn trống, Warn nhiều hơn Error, ghim quá ba, Search trống, số phần tử bị chặn ở 5M dòng)

## 5. Ruler Lens

- [x] 5.1 Hàm thuần mô hình cửa sổ: vị trí con trỏ và kích thước cửa sổ, trả khoảng dòng (kẹp ở hai đầu), chế độ theo ngưỡng 300 dòng, cửa sổ lớn nhất bị chặn; test
- [x] 5.2 Cộng dồn chế độ rộng: khoảng 30 đoạn nhỏ trong cửa sổ cho bốn làn từ các mảng theo dòng, không đọc chữ của dòng nào; test bằng đếm số dòng được đọc
- [x] 5.3 Chế độ hẹp: đọc các dòng trong cửa sổ, tính nền theo rule thắng, vạch level, chấm Marker (màu thật) và chấm Match; test chỉ đọc các dòng trong cửa sổ
- [x] 5.4 Phần tử Lens: lớp phủ ngoài luồng bố cục, không nhận chuột, đặt bên trái con trỏ và kẹp trong chiều cao ruler; dải sáng trên ruler; nhãn giờ hoặc số dòng
- [ ] 5.5 Nối rê chuột: hiện khi vào ruler, ẩn khi rời hoặc khi đang kéo thumb
- [ ] 5.6 ⌥ + cuộn đổi cửa sổ và chuyển chế độ; cuộn không phím phụ vẫn cuộn Main View
- [ ] 5.7 Giữ hình cũ cho tới khi hình mới sẵn sàng; hủy việc của vị trí cũ (đồng bộ nếu dưới ngân sách, nền theo mẫu `filter_hl` nếu 1.1 và đo Lens cho thấy vượt)
- [ ] 5.8 Bấm khi Lens hiện: cuộn tới đầu đoạn nhỏ (rộng) hoặc dòng dưới con trỏ (hẹp); quy tắc Marker 3 px áp dụng trước
- [x] 5.10 Giờ (hoặc số dòng) của dòng Error đầu tiên trong cửa sổ, tìm bằng chia đôi trên số lỗi cộng dồn, kèm chấm Error, không hiện số lượng; test thuần và test Headless
- [x] 5.11 Số Error và Warn ở thanh trạng thái, làn Level của ruler, làn Level và lỗi đầu tiên của Lens, và "nhảy tới lỗi kế tiếp" theo tập dòng qua Filter (`grid::level_totals`, `ruler::count_levels`, `palette_ui::jump_marked`); test Headless `tests/level_counts.rs`
- [ ] 5.9 Test theo từng scenario của `ruler-lens` (ẩn khi rời, ẩn khi kéo, không có số, hai chế độ, cuộn thường, nhảy chính xác, rê nhanh)

## 6. Tài liệu và thuật ngữ

- [x] 6.1 `CONTEXT.md`: thêm **Ruler Lens** (kèm _Avoid_: minimap, magnifier); sửa quy tắc 31 cho khớp (Marker trên ruler là vạch trung tính)
- [x] 6.2 Cập nhật mô tả overview ruler ở `lib.rs` và `grid.rs` cho khớp bốn làn

## 7. Kiểm tra

- [x] 7.1 Chạy các test liên quan bằng `cargo test --test <tên>` (không chạy `cargo build` hay full suite)
- [ ] 7.2 Thử trên file lớn (ít nhất 1M dòng): rê nhanh dọc ruler, ghim hai rule, bật Search, bật Filter; ghi thời gian rê chuột vào `design.md`
- [x] 7.3 Mở lại các câu hỏi còn lại của `design.md` và đóng những câu đã có câu trả lời
