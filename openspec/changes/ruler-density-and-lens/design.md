## Context

Overview ruler (`grid::ruler`, `crates/log_nsh/src/grid.rs`) hiện vẽ hai thứ, mỗi thứ từ một nguồn riêng:

- Error/Warn: `Stats.buckets` (72 đoạn, `RULER_BUCKETS`), mỗi `Bucket` có `errors`, `warns`, nhưng `bucket_mark` chỉ trả 0/1/2. Thống kê lấy từ cả file, không theo Filter.
- Match: `search::marks()` (144 đoạn, `MATCH_BUCKETS`) trả `Vec<bool>`, tính trên các dòng của view.

Cả hai đã đếm được số lượng (`Bucket.errors`; `partition_point(z) - partition_point(a)` trong `marks`), chỉ chưa dùng. Số đoạn cố định, nên ở file lớn mỗi đoạn là hàng chục nghìn dòng và gần như mọi đoạn đều có lỗi.

Dữ liệu cần cho bốn làn đã có sẵn theo từng dòng:

```
 level   LineMeta.level           của Line Index, đếm không đọc dòng (62-71 ms / 1M dòng)
 rule    byte của filter_hl::paint  rule thắng của từng dòng, 1 byte/dòng, song song, hủy được
 match   RowSet của Search          quét 37-83 ms / 1M dòng
 marker  StoredMarker               lưu theo dòng
```

Số đo (1M dòng, release, Apple silicon, từ `.scratch/nsh-smooth-scroll` và `.scratch/performance`): đọc và parse mọi dòng là 2,80 s; một màn hình 60 dòng là 0,15 ms (spike 3M dòng). Ngoại suy tuyến tính lên 5M dòng là suy luận, chưa đo.

Mục tiêu sản phẩm là **review nhanh**: nhìn ruler biết rê vào đâu, rê thì thấy có đáng nhảy không, rồi nhảy. Không phải thống kê hay phân tích log.

## Goals / Non-Goals

**Goals:**

- Ruler dùng được ở file hàng triệu dòng, nơi mô hình có/không hiện làm cả cột đỏ liền.
- Thêm làn Highlight và Marker mà không làm ruler rối khi log có hàng chục module, mỗi module một rule.
- Kính lúp cho biết một vùng có đáng nhảy không, và nhảy chính xác hơn một pixel của ruler.
- Không thêm lượt quét mới: dùng lại các mảng theo dòng đã có.

**Non-Goals:**

- Số lượng, chú giải màu, gom nhóm thông điệp, biểu đồ mật độ theo giờ, "đoạn bất thường so với mức nền".
- Bookmark, Text Highlight, Value Color trên ruler.
- Minimap hình chữ; kính lúp ghim cố định.
- Đổi thumb scroll: vẫn trong suốt, đè lên ruler.

## Decisions

### 1. Cộng dồn từ mảng theo dòng, không lấy mẫu, không chỉ mục mới

Mỗi làn của ruler là tổng theo đoạn của một mảng theo dòng đã có (bảng ở Context). Ruler cộng dồn mỗi mảng một lượt (5 MB byte cho 5M dòng, cỡ vài mili giây), lưu kết quả theo (làn, số đoạn) và tính lại khi mảng đổi hoặc chiều cao đổi. Kính lúp cộng dồn trực tiếp trên mảng, trong cửa sổ của nó.

Cân nhắc khác: (a) lấy mẫu 1/50 dòng, loại vì dữ liệu đầy đủ đã có, lấy mẫu chỉ bỏ sót thứ hiếm. (b) chỉ mục mịn cố định (ví dụ 4096 đoạn) rồi gộp, loại vì kính lúp hẹp cần mịn hơn mức đó và ruler vẫn phải cộng dồn lại khi Filter đổi. (c) giữ `Stats.buckets` làm nguồn Level, loại vì không theo Filter.

### 2. Cường độ tuyến tính, có độ đậm tối thiểu, chia nấc

Độ đậm = số dòng / số dòng của đoạn đậm nhất cùng làn, ánh xạ vào 6 nấc, nấc thấp nhất vẫn thấy rõ. Chia nấc để một batch Live làm đổi vài dòng không đổi nấc của mọi đoạn, nếu không mọi đoạn đổi độ đậm một chút ở mỗi batch và yêu cầu "chỉ vẽ lại làn đã đổi" vô nghĩa.

Cân nhắc khác: thang log. Giữ ở Open Questions; tuyến tính làm cụm lớn nổi bật hơn, đúng mục tiêu "chỗ nào dồn".

### 3. Highlight và Marker trung tính trên ruler và trong kính lúp rộng

Hàng chục màu rule không trộn được trong vài pixel: lấy màu trội cho ra mảng lốm đốm và che các màu khác; trộn RGB cho ra màu nâu xám vô nghĩa. Màu module trả lời "dòng này của ai", còn ruler trả lời "chỗ nào đáng xem". Vì vậy làn Highlight là xám đậm nhạt và làn Marker là vạch trung tính (màu chữ của theme, nên đọc được ở cả theme tối). Màu thật của người dùng chỉ hiện ở kính lúp hẹp, nơi mỗi hàng là một dòng và không có gì để trộn.

Hệ quả: màu của người dùng không còn đụng với đỏ/vàng của Level hay xanh của Match trên ruler, vì ruler chỉ dùng màu cố định.

### 4. Ghim tối đa ba rule lên ruler

Khi mỗi module một rule, hầu như mọi dòng khớp một rule nào đó, nên làn "mọi rule" kín 100% và không chỉ ra gì. Đây là vấn đề đọc được chứ không phải chi phí (byte của `paint` đã có cho mọi rule). Mỗi rule có cờ ghim, lưu cạnh cờ bật/tắt trong danh sách rule của Log Space; làn Highlight chỉ cộng dồn các dòng mà rule thắng là rule được ghim.

Cân nhắc khác: (a) mọi rule, loại vì kín. (b) N rule nhiều dòng nhất, loại vì ruler đổi theo dữ liệu và là phân tích. (c) một ghim toàn cục, loại vì người dùng cần theo dõi hai ba module cùng lúc.

### 5. Level theo Filter

Làn Level cộng dồn `LineMeta.level` trên các dòng của view, cùng tập với Match và `paint`. Số đếm trên status bar vẫn của cả file; chỉ ruler đổi.

### 6. Bấm: vị trí, hoặc sát Marker thì dòng Marker

Bấm trên ruler cuộn tới vị trí tương ứng như track scroll bar (hành vi hiện có). Marker là điểm duy nhất người dùng đặt, nên bấm cách vạch không quá 3 px thì thắng. Trong lúc Lens hiện, vị trí nhảy là đầu đoạn nhỏ hoặc dòng dưới con trỏ trong Lens, nên chính xác hơn pixel của ruler.

### 7. Kính lúp là lớp phủ, không tương tác, không có số

Lens nằm ngoài luồng bố cục (như lớp phủ của dải trên ruler trong `lib.rs`), `pointer_events` không nhận chuột, nên không có nút hay chú giải bấm được; việc nhảy làm bằng bấm trên ruler. Nội dung chỉ là hình và một nhãn giờ (hoặc số dòng).

Hai chế độ theo kích thước cửa sổ, ngưỡng 300 dòng:

- **Rộng:** cộng dồn mảng theo dòng trong cửa sổ thành khoảng 30 đoạn nhỏ, vẽ bốn làn trung tính như ruler.
- **Hẹp:** đọc các dòng trong cửa sổ (đường đã được đo là 0,15 ms cho 60 dòng) và vẽ như Main View thu nhỏ; chỉ ở đây màu thật hiện.

Lens dựng bằng View như ruler (ticket `row-draw-cost` đã đo canvas không nhanh hơn View, và canvas phải vẽ lại khi đổi kích thước). Khoảng 30–60 phần tử mỗi lần rê.

### 8. Rê chuột: giữ hình cũ, hủy việc cũ

Cộng dồn trong cửa sổ cỡ 6% của 5M dòng (khoảng 300 nghìn byte) ước tính dưới 1 ms, nên có thể làm đồng bộ trên luồng giao diện. Nếu đo thấy vượt ngân sách, chuyển sang luồng nền theo mẫu của `filter_hl` (`next_work` và cờ hủy `AtomicBool`). Dù theo cách nào, Lens giữ hình cũ cho tới khi hình mới sẵn sàng. Cửa sổ lớn nhất bị chặn để chi phí có biên.

### 9. Phóng to bằng ⌥ + cuộn; cuộn thường vẫn cuộn view

Cuộn chuột trên ruler hiện cuộn Main View và người dùng đã quen. Dùng ⌥ cho việc mới để không phá hành vi đó.

## Risks / Trade-offs

- **[Thời gian của `paint` ở 5M dòng chưa đo; rule dạng Search Expression đọc `raw_line` từng dòng]** → đo hai loại rule trước khi làm làn Highlight (task 1.1). Nếu quá chậm, làn Highlight chỉ tính rule theo cột trước và hiện dần khi xong.
- **[`paint` chạy trên dòng của view còn Stats lấy cả file]** → quyết định 5. Cần kiểm tra mọi chỗ đọc `Stats.buckets` trước khi bỏ.
- **[Dòng Live tới làm mọi đoạn đổi độ đậm]** → chia nấc (quyết định 2). Chưa biết `paint` có mở rộng theo phần thêm hay chạy lại từ đầu; xem Open Questions.
- **[Ruler kín khi lỗi rải đều khắp file]** → chấp nhận: ruler trung thực nói "lỗi khắp nơi". Chỉ ra thứ gì đó khi không có gì khác biệt là sai.
- **[Làn 2–4 px trên màn hình độ phân giải thấp khó phân biệt]** → làn Match (2 px) là mảnh nhất; theo dõi khi dùng thử, có thể bỏ khoảng trắng giữa các làn.
- **[Lens che các cột bên trái ruler]** → chấp nhận vì chỉ hiện khi rê chuột.
- **[Chi phí rê chuột ở file 5M dòng]** → cửa sổ bị chặn, giữ hình cũ, hủy việc cũ (quyết định 8). Bản mô phỏng tĩnh không phản ánh chi phí thật; cần probe.

## Migration Plan

Cờ ghim của rule là trường mới, mặc định false, nên trạng thái đã lưu đọc vào bình thường. Không cần migration dữ liệu. Hoàn tác là bỏ các làn mới; không có dữ liệu bền nào phụ thuộc vào chúng ngoài cờ ghim.

## Kết quả khi làm (đóng các câu hỏi mở)

- **`paint` và Live (task 1.2).** Cả lượt tính dòng qua Filter lẫn `paint` đọc `file.get()` có theo dõi trong `effect`, và mỗi batch Live đặt lại `file`, nên cả hai chạy lại từ đầu trên mọi dòng (hủy lượt cũ bằng `runs.*.start()`), không mở rộng theo phần thêm. Đó là hành vi có từ trước. Hệ quả cho ruler: lúc Live, các làn Highlight và Level (khi có Filter) tính lại sau mỗi lượt đó; chi phí bằng một lượt Filter, không thêm lượt quét nào.
- **Cửa sổ Lens theo số dòng.** Giữ 6% số dòng của view. Theo khoảng giờ chỉ làm nếu dùng thấy lệch với log nhiều nguồn.
- **Bấm trên ruler.** Lần bấm track vẫn do `grid::bar` nhận (nhảy theo vị trí con trỏ). Vạch Marker có lớp bấm riêng (`grid::ruler_marker_hits`, `BoxNone`, vùng bấm 6 px) nằm trên scroll bar. Khi Lens hiện, bấm vẫn nhảy theo vị trí con trỏ chứ không tới đầu đoạn nhỏ của Lens: hai chỗ khác nhau cỡ một đoạn nhỏ, và chặn lần bấm của scroll bar dễ làm hỏng kéo thumb. Spec "Nhảy chính xác ở chế độ rộng" vì thế chưa được thực hiện đúng chữ.
- **Cuộn thường trên ruler.** Handler cuộn của Lens chỉ làm việc khi giữ ⌥. Chưa kiểm tra bằng app thật xem cuộn thường trên ruler còn cuộn Main View không (Headless không có API cuộn chuột).
- **Thang độ đậm.** Giữ tuyến tính; cần nhìn trên file thật mới biết có quá nhạt không.
- **Nút ghim.** Một biểu tượng ghim ở mỗi hàng rule trong `right_dock.rs` (`rule_row`), không thêm cột.
- **Text Highlight.** Không ghim được; ngoài phạm vi.
- **Level theo Filter.** Làm: số Error/Warn ở thanh trạng thái, làn Level, làn Highlight và Lens đều theo các dòng qua Filter (`grid::passing_rows`, `grid::level_totals`, `ruler::count_levels`); bấm số lỗi nhảy tới lỗi kế tiếp trong tập đó (`palette_ui::jump_marked`). Main View vẫn hiện mọi dòng.
- **Thêm so với đề xuất ban đầu:** Lens hiện giờ của dòng Error đầu tiên trong cửa sổ (không có số lượng).
- **Hình học làn.** Nằm trong `ruler.rs` (module thuần có test, dùng chung cho ruler và Lens), màu dùng token `pal::` có sẵn; không thêm hằng số vào `kit.rs`.

## Số đo (task 1.1)

Probe `filter_hl::tests::probe_paint_of_a_large_file` (`#[ignore]`, chạy tay: `LOG_PROBE_LINES=5000000 cargo test --release --lib filter_hl::tests::probe_paint -- --ignored --nocapture` từ `crates/log_nsh`). File JSON mỗi dòng có `time`, `level`, `module` (20 giá trị `m00`..`m19`) và `msg`. Một lần chạy mỗi cỡ, bản release, trên máy của người làm (macOS, số nhân chưa ghi); số chỉ để so cỡ, không phải đo lặp.

| | 1M dòng | 5M dòng |
|---|---|---|
| Mở file (chỉ mục, đếm Level) | 208 ms | 1,06 s |
| `paint`, 20 rule theo cột (mỗi module một rule) | 2,9 ms | 19 ms |
| `paint`, 5 rule Search Expression (đọc từng dòng) | 943 ms | 4,78 s |
| Làn Highlight: 3 rule ghim, 400 đoạn | 0,47 ms | 2,4 ms (rule cột), 4,0 ms (rule dòng) |
| Lens rộng: đếm 3 rule ghim trong cửa sổ 6% | 37 µs | 171 µs (rule cột), 252 µs (rule dòng) |
| Làn Level, có Filter cho qua mọi dòng (`count_levels`, 400 đoạn) | 0,80 ms | 2,96 ms |
| Làn Level, không Filter (`level_stretches`, 400 đoạn) | 33 µs | 51 µs |

Đọc số:
- **Rule theo cột gần như không tốn gì** (dùng id giá trị có sẵn trong chỉ mục). Rule Search Expression tốn theo số dòng vì phải đọc `raw_line`: gần 5 giây ở 5M dòng. Đây là chi phí của `paint` có từ trước, chạy nền và hủy được; làn Highlight chỉ hiện khi lượt đó xong (rule cột: gần như tức thì, rule dòng: vài giây ở file rất lớn). Ruler và Lens chỉ cộng dồn kết quả, vài mili giây.
- **Lúc Live**, mỗi batch tính lại `paint` từ đầu (xem trên), nên một Log Space 5M dòng có rule Search Expression tốn khoảng 5 giây mỗi batch cho phần tô, kể cả khi không ghim rule nào lên ruler. Ghim không làm thêm lượt quét; vấn đề (nếu có) thuộc về `paint`, ngoài phạm vi change này.
- Phép đếm Level có Filter (`count_levels`) đọc một byte mỗi dòng qua Filter: 3 ms ở 5M dòng khi mọi dòng đều qua. Chạy lại mỗi khi Filter hay file đổi (mỗi batch Live).
- Số của Lens là các phép đếm trong cửa sổ, không gồm việc dựng View. Chưa đo rê chuột thật (task 7.2).
- Lần chạy đầu của probe dùng định dạng log tự nhận dạng không có cột MODULE, nên "20 rule theo cột" bị đọc thành Search Expression và không khớp dòng nào; số đó bị bỏ. Probe giờ khẳng định (`assert_eq!(real, 20)`) rằng cả 20 rule là rule cột thật.

## Còn mở

- Chi phí khi Lens tính trên file 5M dòng *lúc có Filter* (đi qua các dòng của cửa sổ, vài trăm nghìn dòng) và lúc có Marker: chưa đo riêng, chỉ có số của các phép đếm không Filter ở bảng dưới.
- Chi phí rê chuột ở file 1M dòng: Lens tính đồng bộ khi rê (chế độ rộng đọc cộng dồn theo đoạn, chế độ hẹp đọc tối đa 300 dòng, lúc có Filter đi qua các dòng của cửa sổ); chưa đo, cần thử trên file lớn (task 7.2).
- Làn Match 2 px có quá mảnh trên màn hình độ phân giải thấp không; màu rule hay Marker của người dùng có dễ nhầm với Level trong chế độ hẹp không.
