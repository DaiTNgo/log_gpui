# Khi đọc log, có ai quan tâm đến số lượng không

## Question

Câu hỏi của chủ sản phẩm: "khi đọc log thì có ai quan tâm là số lượng không?" Ngữ cảnh: Ruler Lens đặt cạnh scroll bar dọc của Main View (change `ruler-density-and-lens`). Mục tiêu của change là **review nhanh** (biết nên nhìn chỗ nào, có đáng nhảy không), không phải thống kê hay phân tích log. Đã quyết định: lens và ruler không hiện số lượng, chỉ có cường độ màu và một nhãn giờ (`design.md` Non-Goals, Decision 7; `specs/ruler-lens/spec.md` "Lens chỉ có hình và một nhãn"). Ghi chú này tìm bằng chứng cho hay chống quyết định đó, qua bốn câu:

1. Khi đọc/triage log, người ta hỏi "bao nhiêu?" hay hỏi "ở đâu / khi nào / có phải một đợt dồn không / cái đầu tiên là gì"?
2. Các công cụ phổ biến vẫn hiện số nào, ở đâu, tài liệu nói số đó để làm gì?
3. Có lý giải thiết kế hay phản hồi người dùng nào về việc hiện số trong scroll bar, ruler hay minimap?
4. Khác nhau giữa số đếm làm **tín hiệu triage** ("ở đây có gì không") và số đếm làm **chỉ số phân tích**.

Quy ước (giống `log-debugging-user-behavior.md`):

- Mọi nguồn đọc ngày 2026-12-19. Nguồn mã (GitHub) đọc ở nhánh `main`/`master` tại thời điểm đó, không ghim commit; số dòng có thể lệch ở bản sau.
- **[Suy luận]**: tôi suy ra, nguồn không nói.
- **[Không tìm thấy]**: đã tìm mà không có bằng chứng. **[Không đọc được]**: nguồn tồn tại nhưng tôi không đọc được toàn văn, không dùng để kết luận.
- **[Nguồn phụ]**: blog, diễn đàn hay thảo luận PR; yếu hơn tài liệu/mã chính thức.
- Một số trang tài liệu được đọc qua công cụ tóm tắt trang; chỗ nào quan trọng tôi đối chiếu với mã nguồn (ghi rõ).
- Nghiên cứu nền: `docs/research/log-debugging-user-behavior.md` (gọi là "ghi chú hành vi"). Không lặp lại ở đây.

## Short answer

- **Có người quan tâm đến số, nhưng ở chỗ khác và cho việc khác.** Số đếm xuất hiện ở ô tìm kiếm ("3 of 40"), thanh trạng thái, widget tổng lỗi, và biểu đồ histogram. Dùng để biết đã đi hết kết quả chưa, đã lọc còn bao nhiêu, tổng lỗi của file, và hình dạng theo thời gian (đợt dồn, đợt sụt).
- **Trên scroll bar, overview ruler, minimap thì mọi công cụ đã đọc chỉ vẽ vị trí và (đôi khi) cường độ, không có chữ số**: lnav, klogg, VS Code, Zed, JetBrains, Wireshark. Số đứng ở phần tử riêng cạnh đó. klogg có chia 3 nấc đậm nhạt theo số kết quả trong một pixel, không hiện số.
- **Người đọc log để triage hỏi "ở đâu, khi nào, có dồn không, cái đầu tiên"; "bao nhiêu" chỉ thành câu hỏi khi chuyển sang giám sát/phân tích** (tỷ lệ lỗi, spike). Bằng chứng trực tiếp về tần suất của từng câu hỏi: **[Không tìm thấy]**.
- Kết luận: giữ "không số" trong lens là hợp lý. Số vẫn có chỗ của nó và log_nsh đã có hai chỗ (Search "n of N", status bar). Không có bằng chứng nào cho thấy người dùng đòi số trong scroll bar, nhưng đây là bằng chứng từ sự vắng mặt, không phải từ phản hồi người dùng (§5).

## 1. Công cụ nào hiện số nào, ở đâu, để làm gì

| Công cụ | Số đếm có hiện | Ở đâu | Tài liệu/mã nói nó để làm gì | Scroll bar/ruler có số không |
|---|---|---|---|---|
| lnav | Vị trí hit hiện tại, tổng số hit, từ khóa tìm; số bộ lọc đang bật và số dòng bị ẩn | Status bar dưới và filter status ([ui](https://docs.lnav.org/en/latest/ui.html), mục Bottom Status Bar, Filter status) | Báo trạng thái tìm/lọc. Tài liệu không nêu mục đích sâu hơn | Không. Scroll bar chỉ đánh dấu vị trí lỗi/cảnh báo (đỏ, vàng), hit tìm (tick trái), bookmark (tick phải) ([ui, đoạn về 'scrollbar'](https://github.com/tstack/lnav/blob/master/docs/source/ui.rst)) |
| lnav HIST | Cột chồng theo level và theo bookmark, theo thời gian | View riêng, phím `i` | "stacked bar chart of messages over time" ([ui, mục HIST](https://docs.lnav.org/en/latest/ui.html)). Tài liệu không nói có số chữ **[Không tìm thấy]** | Không phải scroll bar |
| lnav TIMELINE | Sparkline "số lỗi và cảnh báo so với tổng số message" của từng operation | View riêng | Mỗi hàng là một operation/thread/file ([ui, mục TIMELINE](https://docs.lnav.org/en/latest/ui.html)). Là tỷ lệ so với tổng, không phải số tuyệt đối | Không |
| klogg | Không thấy số đếm hiển thị trong tài liệu **[Không tìm thấy]** | Match overview bên phải | "view of the position of matches" ([DOCUMENTATION.md](https://github.com/variar/klogg/blob/master/DOCUMENTATION.md)) | Mã: nhiều match chung một pixel thì tăng "weight" tối đa 3 nấc, vẽ bằng độ mờ; comment "multiple matches to look darker than a single one" ([overview.h `WEIGHT_STEPS = 3`](https://github.com/variar/klogg/blob/master/src/ui/include/overview.h), [overviewwidget.cpp paintEvent](https://github.com/variar/klogg/blob/master/src/ui/src/overviewwidget.cpp), [overview.cpp recalculatesLines](https://github.com/variar/klogg/blob/master/src/ui/src/overview.cpp)). Không có chữ số |
| VS Code | Find widget "{0} of {1}", thêm "+" khi chạm trần 19999 ([findWidget.ts](https://github.com/microsoft/vscode/blob/main/src/vs/editor/contrib/find/browser/findWidget.ts) L77, L460-479; `MATCHES_LIMIT` ở [findModel.ts](https://github.com/microsoft/vscode/blob/main/src/vs/editor/contrib/find/browser/findModel.ts) L81). Status bar tổng lỗi/cảnh báo ([Editing evolved](https://code.visualstudio.com/docs/editing/editingevolved)) | Ô Find; status bar | Tooltip trong mã: chỉ 19999 kết quả đầu được tô, nhưng mọi thao tác tìm vẫn chạy trên toàn văn bản. Docs: Problems panel mở từ tổng lỗi | Không. Overview ruler vẽ vạch cao tối thiểu 6 px, vạch chạm nhau thì gộp thành một ([decorationsOverviewRuler.ts](https://github.com/microsoft/vscode/blob/main/src/vs/editor/browser/viewParts/overviewRuler/decorationsOverviewRuler.ts) `MIN_DECORATION_HEIGHT = 6`, đoạn "merge into prev"). Docs nói match, lỗi/cảnh báo hiện trên overview ruler ([codebasics](https://code.visualstudio.com/docs/editing/codebasics), [editingevolved](https://code.visualstudio.com/docs/editing/editingevolved)) |
| Zed | Buffer search: `"{}/{}"` (vị trí/tổng) ([buffer_search.rs](https://github.com/zed-industries/zed/blob/main/crates/search/src/buffer_search.rs) L192) | Thanh search | Mã chỉ cho hiển thị, không nêu mục đích | Không. Scrollbar có marker cho search_results, diagnostics, selected_text, git_diff; docs không nhắc số ([all-settings, mục `scrollbar`](https://zed.dev/docs/reference/all-settings)). Marker vẽ theo khoảng pixel có chiều cao tối thiểu ([element.rs `marker_quads_for_ranges`](https://github.com/zed-industries/zed/blob/main/crates/editor/src/element.rs)) |
| JetBrains | Widget góc trên phải: "how many problems of each severity" trong file | Widget, tách khỏi scroll bar | Bấm mở Problems; nút Next/Previous Highlighted Error đi theo mức nghiêm trọng ([File and project-wide analysis](https://www.jetbrains.com/help/idea/file-and-project-wide-analysis.html)) | Không. Error stripe: đánh dấu để "access the lines without scrolling"; rê vào một vạch thì tooltip nói **vấn đề cụ thể**, bấm thì nhảy tới dòng (cùng trang). Tức là hai phần tử, hai việc: stripe = đi đâu, widget = bao nhiêu |
| Wireshark | Status bar: Packets, Displayed, Marked, Dropped ([Status bar](https://www.wireshark.org/docs/wsug_html_chunked/ChUseStatusbarSection.html)) | Status bar | Tổng số bắt được, số sau display filter, số đã đánh dấu | Không. "Intelligent Scrollbar" là bản đồ thu nhỏ, mỗi packet một dòng ([Packet List pane](https://www.wireshark.org/docs/wsug_html_chunked/ChUsePacketListPaneSection.html)). Mã: bản đồ gần chỉ vẽ một cửa sổ quanh vùng đang xem, tô theo màu coloring rule, nhiều rule thì chia sọc; bản đồ xa chỉ vẽ tick màu chữ alpha 0,3 cho dòng Marked/Ignored/Time-ref ([packet_list.cpp](https://github.com/wireshark/wireshark/blob/master/ui/qt/packet_list.cpp) `drawNearOverlay` L3606, `drawFarOverlay` L3711). Comment trong [overlay_scroll_bar.cpp](https://github.com/wireshark/wireshark/blob/master/ui/qt/widgets/overlay_scroll_bar.cpp): "could graph something useful (e.g. delay times)", tức là có ý định nhưng chưa làm |
| Chrome DevTools | Sidebar Console: tổng message, số "user messages", số message theo nguồn; Issues panel đếm tài nguyên bị ảnh hưởng theo từng issue | Sidebar, Issues | Dùng để biết message đến từ đâu và lọc bỏ message của trình duyệt ([Log messages](https://developer.chrome.com/docs/devtools/console/log), [Issues](https://developer.chrome.com/docs/devtools/issues)) | Không có scroll bar overview |
| Splunk | Số event mỗi cột timeline, hiện **khi rê chuột**; legend "1 hour per column" | Timeline trên danh sách event | "spot patterns, clusters, spikes, and drops"; bấm cột để thu hẹp khoảng thời gian ([Use the timeline](https://help.splunk.com/en/splunk-enterprise/search/search-manual/10.4/retrieve-events/use-the-timeline-to-investigate-events)) | Không phải scroll bar |
| Grafana (Explore) | Histogram "Logs volume" đếm dòng theo bucket thời gian, tách theo level với Loki; phía trên danh sách có số log nhận được | Histogram và đầu danh sách | Cho thấy log phân bố thế nào theo thời gian ([Logs integration](https://grafana.com/docs/grafana/latest/explore/logs-integration/)). Mục đích sâu hơn: **[Không tìm thấy]** | Không phải scroll bar |
| Kibana Discover | Chart phân bố kết quả theo thời gian ([Discover](https://www.elastic.co/docs/explore-analyze/discover/discover-get-started)). Số hit: **[Không tìm thấy]** trên trang đã đọc | Trên bảng document | Trang chỉ mô tả chart là phân bố theo thời gian | Không phải scroll bar |
| Datadog | Facet liệt kê giá trị kèm số log khớp; bấm để thu hẹp ([Facets](https://docs.datadoghq.com/logs/explorer/facets/)) | Panel facet | Facet dùng để tìm, lọc, phân tích | Không phải scroll bar |
| Notepad++ | Nút Count đếm số khớp trong tài liệu, kết quả hiện ở vùng thông báo của hộp Find ([manual](https://npp-user-manual.org/docs/searching/)) | Hộp Find | Đếm là một hành động riêng, bấm mới có | Manual không mô tả đánh dấu trên scroll bar |
| less | Không hiện tổng số kết quả; `=` hiện số dòng, byte offset, phần trăm ([less(1)](https://man7.org/linux/man-pages/man1/less.1.html)) | Dòng prompt | Báo vị trí trong file | Không có scroll bar |
| Sublime Text | **[Không tìm thấy]**: trang docs thử đọc trả 404, không dùng | | | |

Nhận xét **[Suy luận]** từ bảng:

- Các công cụ chia việc rất đều: **vị trí đi với scroll bar, số đi với ô tìm kiếm / thanh trạng thái / widget / histogram.** Không công cụ nào trong bảng in chữ số lên scroll bar hay ruler. (Đây là bằng chứng từ sự vắng mặt; xem §5.)
- Ngoại lệ gần nhất về "số xuất hiện lúc rê chuột" là Splunk timeline, nhưng đó là histogram (cột theo thời gian), không phải thanh cuộn, và mục đích tài liệu nêu vẫn là hình dạng: cụm, đỉnh, đáy.
- Số đếm được hiện liên tục ở những chỗ trả lời một câu hỏi trạng thái ("tôi đang ở kết quả thứ mấy", "đã lọc còn bao nhiêu dòng").

## 2. Người đọc log thực sự hỏi gì

Từ ghi chú hành vi (không đọc lại toàn bộ; mục tham chiếu theo ghi chú đó):

- Barik et al. (ICSE-SEIP 2016): troubleshooting là mở log, lọc, tìm (Ctrl+F chữ "unexpected" thì "takes you pretty much to where some of the errors have happened"), nhận ra pattern, tương quan theo ID, ghép nhiều file, so sánh run tốt với run lỗi (ghi chú hành vi §1 và TL;DR).
- Câu hỏi nổi bật trong các hoạt động đó là **ở đâu** (tìm chữ để tới chỗ lỗi), **thứ tự/khi nào** (ghép timeline), **cái nào khác** (so sánh run). Không có hoạt động nào trong danh sách của Barik có tên là "đếm".
- SRE book ch.12: bắt đầu bằng thời điểm và thay đổi gần nhất; vẽ đồ thị, chú thích thời điểm deploy, và loại giả thuyết "spike lưu lượng" vì độ trễ còn kéo dài sau khi spike hết ([Effective Troubleshooting](https://sre.google/sre-book/effective-troubleshooting/)). Ở đây "burst" là câu hỏi về **hình dạng theo thời gian**, không phải số tuyệt đối.
- Dapper bắt đầu từ service và cửa sổ thời gian rồi histogram (ghi chú hành vi §1, §2.1).

Bằng chứng mới tôi đọc thêm:

1. **Barik §5.3.1** (đọc lại PDF, giải nén tay vì công cụ tóm tắt không đọc được). Troubleshooting được mô tả là "looking for patterns in log data or telemetry". Khi nói về **giám sát** (§5.3.2 theo outline; tôi suy ra mục từ vị trí đoạn trích), một người nói đó là "mental pattern recognition" để thấy "things are looking good, things are not looking good" ([Barik](https://www.microsoft.com/en-us/research/wp-content/uploads/2016/02/ICSE-logging-submisson.pdf)). Đó là đánh giá hình dạng, không phải đếm. Ngược lại, một người nói về **triage work item** (§5.4.2) dùng "the number of bug reports" để quyết định mức điều tra tiếp: đó là số của báo cáo lỗi, không phải số dòng log. Tôi đọc ra không có đoạn nào của Barik nói về đếm dòng log.
2. **SRE ch.12** có nhắc histogram tỷ lệ lỗi và độ trễ cho từng loại RPC để thấy cái gì không khỏe, và lấy mẫu 1/1000 cho dịch vụ lưu lượng lớn (cùng trang). Đây là bối cảnh giám sát/metric, đúng loại "chỉ số phân tích".
3. **Byrd, 1999** (xem §4) mô tả bài toán của scroll bar có đánh dấu: người dùng cần quyết định "where to focus their attention", tài liệu hay đoạn nào đáng xem kỹ hơn.
4. **Splunk** nói timeline giúp thấy cụm, spike, sụt (§1). **lnav** có phím `e`/`E` nhảy tới lỗi kế tiếp và TIMELINE hiện thanh theo thời gian (ghi chú hành vi §2.2, §4).

Tóm lại **[Suy luận]**: khi **triage** người ta hỏi bốn câu, và chúng khớp với thứ lens đã có.

| Câu hỏi khi triage | Cần gì | Lens có chưa |
|---|---|---|
| Ở đâu có lỗi / chỗ cần xem? | Vị trí | Có (vị trí vạch, 4 làn) |
| Khi nào? | Một mốc giờ | Có (nhãn giờ) |
| Có dồn thành một đợt không? | Cường độ **tương đối** với vùng quanh | Có (độ đậm, 6 nấc) |
| Cái đầu tiên là cái nào? | Thứ tự, nhảy tới đầu cụm | Có (bấm nhảy tới đầu đoạn nhỏ) |
| Có bao nhiêu? | Số tuyệt đối | Không, theo thiết kế |

"Có bao nhiêu" chỉ trở thành câu hỏi chính ở các việc **ngoài** triage: báo cáo ("sự cố có 4.321 lỗi"), so sánh giữa hai run, ngưỡng cảnh báo. Bằng chứng về việc dev/support/QA đếm số dòng log khi review: **[Không tìm thấy]**.

## 3. Số làm tín hiệu triage so với số làm chỉ số phân tích

Phân biệt này là **[Suy luận]** của tôi, dựa trên cách các công cụ ở §1 dùng số:

| | Số như tín hiệu triage | Số như chỉ số phân tích |
|---|---|---|
| Câu hỏi | "Ở đây có gì không?", "có đáng nhảy không?" | "Bao nhiêu? Tăng hay giảm? Vượt ngưỡng chưa?" |
| Dạng thông tin cần | 0 hay khác 0; to hay nhỏ so với xung quanh | Giá trị chính xác, so sánh giữa các lần đo |
| Ví dụ trong công cụ | Vạch overview ruler có/không; klogg 3 nấc đậm; JetBrains stripe | Splunk hover count, Grafana logs volume, Datadog facet count, Wireshark "Displayed" |
| Chấp nhận mất độ chính xác? | Có | Không |
| Chỗ hợp | Tại chỗ đang đọc, không rời mắt | Phần tử riêng: histogram, facet, status bar |

Điểm quan trọng cho log_nsh: **0 so với khác 0 là một con số**, và lens đã chuyển nó thành hình: nấc thấp nhất vẫn thấy rõ (`design.md` Decision 2). Độ đậm tuyến tính theo số dòng của đoạn đậm nhất cùng làn, nên lens vẫn truyền **đại lượng tương đối**, chỉ không in số. klogg làm cùng việc ở mức thô hơn (3 nấc; xem §1).

## 4. Bằng chứng cho và chống số lượng trong scroll bar, ruler, minimap

### 4.1 Ủng hộ "không số, chỉ vị trí và cường độ"

- **Byrd, *A Scrollbar-based Visualization for Document Navigation*, Digital Libraries '99** ([PDF](https://ciir-publications.cs.umass.edu/pub/web/getpdf.php?id=162), DOI 10.1145/313238.313283; đọc bằng cách giải nén tay luồng PDF). Mục tiêu của scroll bar có icon là giúp người dùng quyết định "where to focus their attention" và tìm nhanh phần có khả năng liên quan; icon cho biết **vị trí** các lần xuất hiện của từ truy vấn. Tác giả mô tả scroll bar kiểu này như một fisheye với "degree-of-interest function" bằng 0 cho chỗ không có đặc trưng, dùng **màu hoặc cường độ thay cho diện tích** để thể hiện độ nổi bật. Số lần xuất hiện của từ không nằm trong scroll bar; ví dụ trong bài đọc số lần từ ngay trong cửa sổ văn bản. Tác giả cũng nhận: khó phân biệt hơn khoảng 5 màu, hướng giải quyết là gom nhóm từ khóa. Hỗ trợ trực tiếp cho quyết định Highlight trung tính (Decision 3, hàng chục rule không trộn được trong vài pixel).
  - **Giới hạn:** nghiên cứu nhỏ (6 người, rồi 20 người). Người dùng ưa visualization có ý nghĩa thống kê, nhưng số liệu khách quan "inconclusive" (kết luận bài). Nó ủng hộ thiết kế, không chứng minh hiệu quả.
- **klogg**: mã tự giới hạn ở 3 nấc đậm, comment nêu ý "nhiều match trông đậm hơn một match" ([overviewwidget.cpp](https://github.com/variar/klogg/blob/master/src/ui/src/overviewwidget.cpp)). Tức một viewer log đã đi đúng hướng "cường độ, không số".
- **JetBrains** tách rõ stripe (đi tới đâu, rê thì ra vấn đề cụ thể) và widget (bao nhiêu mỗi mức) ([doc](https://www.jetbrains.com/help/idea/file-and-project-wide-analysis.html)). Là ví dụ thiết kế một sản phẩm có cả hai và chọn không trộn.
- **Wireshark** vẽ tick của dòng đã đánh dấu bằng màu chữ alpha 0,3 ở bản đồ xa ([packet_list.cpp](https://github.com/wireshark/wireshark/blob/master/ui/qt/packet_list.cpp) L3740-3757): trung tính, không mã màu theo loại. Gần với quyết định làn Marker trung tính (Decision 3).
- **VS Code, Zed** gộp/clamp vạch về chiều cao tối thiểu thay vì thêm số ([decorationsOverviewRuler.ts](https://github.com/microsoft/vscode/blob/main/src/vs/editor/browser/viewParts/overviewRuler/decorationsOverviewRuler.ts), [element.rs](https://github.com/zed-industries/zed/blob/main/crates/editor/src/element.rs)).
- **Lý giải về chống rối của Zed**: PR [#22364](https://github.com/zed-industries/zed/pull/22364) thêm lọc mức nghiêm trọng cho marker diagnostics vì mức thấp "can otherwise clutter the scrollbar". Cách giải là ẩn bớt, không phải thêm thông tin. **[Nguồn phụ]** vì là mô tả PR, không phải tài liệu thiết kế. Thảo luận không bàn đến số đếm.

### 4.2 Ủng hộ có số, hoặc chống "không số"

- **Splunk**: timeline có số khi rê chuột, và dùng được để quyết định bấm cột nào. Nhưng là histogram thời gian, không phải scroll bar (§1).
- **Grafana, Datadog, Chrome sidebar**: số rất hữu ích khi người dùng muốn **lọc theo giá trị** (facet) hoặc xem nguồn message. Đó là phân tích/lọc, và ở panel riêng.
- **Byrd** ghi nhận người dùng thích visualization (đánh giá chủ quan rất cao), nhưng nó không có số. Không có bằng chứng ngược lại trong bài.
- **Phản hồi người dùng đòi số trong scroll bar**: **[Không tìm thấy]**. Tôi tìm trên GitHub (issue/PR của các editor) và không gặp đề xuất nào yêu cầu hiện số đếm hay gộp mật độ trên scroll bar; các đề xuất xoay quanh việc thêm marker (diagnostics, search, git), ưu tiên khi chồng nhau, và tắt/bật theo mức. Kết quả tìm kiếm này **[Nguồn phụ]**, chỉ là một lượt tìm, không phải khảo sát.
- **Phản hồi người dùng chống việc hiện số trong scroll bar**: cũng **[Không tìm thấy]**.

### 4.3 Đọc kết quả

Bằng chứng ủng hộ "không số" là: (a) thiết kế của nhiều công cụ trưởng thành đều tách số ra phần tử khác; (b) Byrd lập luận scroll bar có đánh dấu phục vụ việc chọn chỗ cần xem, với cường độ thay cho diện tích; (c) klogg dùng nấc đậm nhạt. Điểm yếu: (a) là bằng chứng từ sự vắng mặt, vì công cụ có thể thiếu số do hạn chế diện tích pixel hay do chưa ai nghĩ tới, không phải vì đã thử và thấy tệ; (b) và (c) là lý giải/triển khai của một bên, không có phép đo.

## 5. Hệ quả cho Ruler Lens của log_nsh

1. **Giữ "không số" trong lens và ruler.** Bốn câu hỏi triage ở §2 đều được trả lời bằng vị trí, giờ, độ đậm và nhảy tới đầu cụm. Các công cụ ở §1 đều không in số lên scroll bar. Việc này khớp mục tiêu "review nhanh, không phải phân tích" của chủ sản phẩm.
2. **Ba chỗ có số trong log_nsh đã có hoặc nên giữ ở chỗ đó:**
   - Search "n of N" trên thanh tìm kiếm: đã có, `search::position_text` trả "2 of 5", "5 matches", "No matches" (`crates/log_nsh/src/search.rs`). Giống `{0} of {1}` của VS Code và `{}/{}` của Zed, vì nó trả lời "tôi đang ở kết quả nào và còn bao nhiêu". Không nên chuyển vào lens.
   - Số lỗi/cảnh báo trên status bar: đã có và là của cả file (`design.md` Decision 5). Giống widget của JetBrains.
   - Ruler theo Filter (Decision 5) còn status bar theo cả file. **[Suy luận]** Nếu lens in số, nó sẽ là số theo Filter đứng cạnh số theo cả file trên status bar và hai số lệch nhau. Đây là lý do nội bộ thêm để không in số.
3. **Cái duy nhất đáng cân nhắc nếu sau này có người đòi số**: hiện sau khi rê dừng một lúc, kiểu rê-để-xem của Splunk (số xuất hiện khi hover) hoặc để ở thanh Search/status bar, **không** trong dải cường độ. Hiện không có bằng chứng phải làm; chỉ ghi lại để quyết định có căn cứ. **[Suy luận]**
4. **Cẩn trọng về "cường độ cũng là số".** Độ đậm tuyến tính theo số dòng truyền đại lượng tương đối. Khi một cụm khổng lồ làm các đoạn khác nhạt hẳn (Open Question trong `design.md` về thang log), người dùng có thể coi các đoạn nhạt là "không có gì". Nấc thấp nhất có độ đậm tối thiểu (Decision 2) lo chuyện này; nên kiểm tra khi dùng thử, đúng như Open Question đã ghi.
5. **Làn Highlight/Marker trung tính** được củng cố bởi Byrd (khó phân biệt hơn ~5 màu) và Wireshark (tick marked trung tính ở bản đồ xa). Việc dùng màu thật chỉ ở lens hẹp tương tự bản đồ gần của Wireshark (mỗi dòng một hàng, tô màu coloring rule).

## 6. Open / not found

- **[Không tìm thấy]** Nghiên cứu đo tần suất các câu hỏi khi triage log ("ở đâu", "khi nào", "bao nhiêu"). Barik và SRE book cho hoạt động và quy trình, không cho tần suất của từng câu hỏi.
- **[Không tìm thấy]** Phản hồi người dùng cho hoặc chống việc hiện số trong scroll bar/ruler/minimap của VS Code, Zed, JetBrains, lnav, klogg, Wireshark.
- **[Không tìm thấy]** Lý giải thiết kế chính thức (design doc) của VS Code, Zed, JetBrains về việc vì sao overview ruler không có số. Chỉ có hành vi trong mã và tài liệu người dùng.
- **[Không tìm thấy]** Việc người dùng đếm số dòng log khi review (dev/support/QA). Chỉ có chỉ báo gián tiếp (Splunk timeline, SRE histogram) cho nhóm giám sát.
- **[Không tìm thấy]** Sublime Text: trang docs thử đọc trả 404; không dùng.
- **[Không tìm thấy]** Kibana Discover: số hit không có trên trang đã đọc; chỉ có "Chart" phân bố theo thời gian. Mục đích của histogram Grafana ngoài "cho thấy phân bố" cũng không nêu.
- **[Không đọc được]** Cockburn, Karlson, Bederson, *A review of overview+detail, zooming, and focus+context interfaces*, ACM Computing Surveys 2008: PDF không tách chữ được bằng công cụ có sẵn; tôi chỉ biết khung phân loại từ kết quả tìm kiếm. Không dùng để kết luận. Đây là nguồn khung tốt nên đọc tiếp.
- **[Không đọc được]** Hearst, TileBars (CHI 1995): tôi chỉ biết qua mô tả trong bài Byrd (hiển thị tần suất và phân bố thuật ngữ trong từng tài liệu); không đọc bản gốc.
- Mục chính xác của một số trích dẫn Barik (§5.3.2 và §5.4.2) tôi suy từ vị trí đoạn trong văn bản trích tay, không đối chiếu số mục của bản in.
- Một số trang tài liệu (VS Code docs, Zed docs, JetBrains, Chrome, Splunk, Grafana, Kibana, Datadog, Notepad++, Wireshark docs, less) được đọc qua công cụ tóm tắt trang, chưa đối chiếu từng câu với văn bản gốc. Các khẳng định về lnav ui, klogg, VS Code `findWidget.ts`/`decorationsOverviewRuler.ts`, Zed `buffer_search.rs`, Wireshark `packet_list.cpp` đã đối chiếu trực tiếp với mã/tệp nguồn.
- Câu hỏi mở cho chủ sản phẩm: nếu sau này người dùng muốn "bao nhiêu lỗi trong vùng này", nên đặt ở status bar (theo vùng đang chọn) hay ở một hành động riêng (như nút Count của Notepad++) thay vì trong lens? Không có bằng chứng quyết định.
