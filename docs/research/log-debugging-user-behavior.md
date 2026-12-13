# Người ta thực sự debug bằng log và lần theo trace như thế nào

## Question

Developer, SRE/on-call, support và QA làm gì hằng ngày khi debug bằng log và lần theo một request qua nhiều dòng, nhiều file, nhiều service? Mục tiêu là thiết kế UX của log_nsh cho khớp thói quen thật. Ghi chú này trả lời năm câu:

1. Vòng lặp làm việc điển hình: một phiên bắt đầu từ đâu, thu hẹp bằng gì, mở rộng ngữ cảnh quanh một hit thế nào, nhảy giữa file/service, so sánh run tốt với run lỗi, follow live trong lúc tái hiện lỗi.
2. Các micro-action lặp lại (`less`, `grep`, `tail -f`, lnav, klogg), copy, đánh dấu, chia sẻ, ghi chú.
3. Lần theo trace: correlation ID, `trace_id`/`span_id`, thread, và cách các công cụ hỗ trợ "xem mọi dòng của request này".
4. Các điểm đau đã biết và bằng chứng.
5. Bằng chứng thực nghiệm/học thuật.

Quy ước:

- Mọi nguồn được đọc ngày 2026-12-13. Mỗi khẳng định có link và mục (section) của nguồn.
- **[Suy luận]** đánh dấu điều tôi suy ra, không phải nguồn nói.
- **[Không đọc được]** đánh dấu nguồn tôi không đọc được toàn văn. Khi đó tôi không dùng nội dung của nó để kết luận.
- Thuật ngữ in đậm hoặc viết hoa như Log Space, Focus Tab, Bookmark lấy từ `CONTEXT.md`.
- Phần TL;DR và Implications xếp hạng theo tần suất và mức quan trọng. Thứ hạng là **[Suy luận]** từ bằng chứng bên dưới; không có nghiên cứu nào đo tần suất của từng micro-action.
- Ghi chú liền kề về schema OTel và trace link: `docs/research/opentelemetry-logs-schema-and-viewer-ui.md`.

## TL;DR

- **Người ta làm việc với log theo kiểu "thư ký": mở trong editor, Ctrl+F, lọc, ghép, so sánh.** Barik et al. (Microsoft, ICSE-SEIP 2016) phỏng vấn 28 người và khảo sát 1.823 người. Nghiên cứu tìm ra sáu thao tác khi troubleshoot: (1) lọc, (2) tìm, (3) nhận ra pattern, (4) tương quan theo ID, (5) **ghép nhiều file thành một timeline**, (6) **so sánh run thành công với run thất bại**. Vấn đề bị chấm tệ nhất ở hầu hết hoạt động là **ghép dữ liệu từ nhiều nguồn**. ([Barik §1, §5.3.1](https://www.microsoft.com/en-us/research/wp-content/uploads/2016/02/ICSE-logging-submisson.pdf))
- **Log và print vẫn là công cụ debug chính, song song với debugger.** Trong khảo sát của Beller et al. (ICSE 2018), 72,2% xem log file và 71,6% dùng print statement. Khoảng một nửa phiên debug kéo dài tối đa 40 giây. ([Beller SR1, WR4](https://www.spinellis.gr/pubs/conf/2018-ICSE-debugging-analysis/html/BSSZ18.pdf)) Khi xem trạng thái chương trình, dev trên livestream dùng log statement trong 70% số lần, breakpoint trong 30%. ([Alaboudi & LaToza §4.2](https://arxiv.org/abs/2105.02162))
- **Log làm chẩn đoán nhanh hơn rõ rệt.** Các bug report có kèm log được giải quyết nhanh hơn 2,2 lần (median). ([Yuan et al. ICSE 2012, Finding 2](https://cs.uwaterloo.ca/~m2nagapp/courses/CS846/1171/papers/yuan_icse12.pdf))
- **"Lọc nhưng không mất chỗ" là mẫu chung của các viewer tốt.** klogg có main view luôn đầy đủ và filtered view ở dưới; click vào filtered view thì nhảy main view tới dòng đó ([klogg docs](https://github.com/variar/klogg/blob/master/DOCUMENTATION.md)). Trong lnav, dòng đã mark luôn hiện dù filter đang ẩn nó ([lnav Filtering](https://docs.lnav.org/en/latest/usage.html)). Mô hình Main View + Bottom View của log_nsh (ADR-0008, ADR-0021) đúng là mẫu này.
- **Loại bỏ nhiễu (negation) có mặt ở mọi công cụ.** Ví dụ: `grep -v`, `&!pattern` của less, `:filter-out` của lnav, `-tag:` của Logcat, `-url:` của Chrome, `not` của klogg, "filter out value" của Grafana và Datadog. log_nsh chỉ có Hide Mode trên giá trị cột; Search không có phủ định (rule 9).
- **"Xem mọi dòng của request này" được làm bằng một cú click từ giá trị ID** (Grafana "filter for value", Datadog include/exclude, Tempo "Logs for this span", lnav opid timeline). ID là giá trị có cardinality cao. Trong log_nsh, cột có hơn 1000 giá trị khác nhau thì không filter được, nên con đường duy nhất là gõ ID vào Search.
- **Ngữ cảnh quanh một hit** được cung cấp bằng `grep -C`, `z`/`Z` của lnav (đếm theo cả message, gồm continuation line), Kibana (mặc định 5 tài liệu mỗi phía, bước tăng 5), Grafana "Show context" và Datadog "View in context". Lưu ý: Kibana và Datadog bỏ filter khi xem ngữ cảnh.
- **Lệch đồng hồ là thật và các công cụ tự bù.** Dapper dùng thứ tự gửi/nhận RPC để chặn timestamp. Tempo khuyên nới cửa sổ log ±2s quanh span vì log thường lệch khỏi biên span. Rule L8 của log_nsh (không chỉnh skew) là lựa chọn đơn giản, có bằng chứng phản biện.

## 1. Bằng chứng thực nghiệm

| Nghiên cứu | Phương pháp | Phát hiện liên quan đến UX |
|---|---|---|
| Barik, DeLine, Drucker, Fisher, *The Bones of the System*, ICSE-SEIP 2016 ([PDF](https://www.microsoft.com/en-us/research/wp-content/uploads/2016/02/ICSE-logging-submisson.pdf)) | 28 phỏng vấn bán cấu trúc và khảo sát 1.823 người tại Microsoft (§1, §3) | Event data được dùng trong 8 hoạt động, xuyên suốt mọi vai trò (§1 finding 1). Troubleshooting (§5.3.1): người ta mở log trong text editor ("open it in Notepad and browse through it"), rồi lọc, tìm (Ctrl+F tìm chữ "unexpected"), nhận ra pattern, tương quan theo ID, ghép nhiều file thành một timeline, và so sánh run thành công với run thất bại. Vấn đề bị chấm tệ nhất là ghép dữ liệu từ nhiều nguồn; các vấn đề tiếp theo là độ dễ dùng của công cụ, khối lượng việc thủ công và thời gian bỏ ra (§1 finding 3). Kết luận (§8) nói đến "the amount of clerical effort". |
| Yuan, Park, Zhou, *Characterizing Logging Practices in Open-Source Software*, ICSE 2012 ([PDF](https://cs.uwaterloo.ca/~m2nagapp/courses/CS846/1171/papers/yuan_icse12.pdf)) | Khai thác lịch sử của Apache httpd, OpenSSH, PostgreSQL, Squid; 250 failure report | Cứ khoảng 30 dòng code có một dòng log (Finding 1). Log giảm thời gian chẩn đoán median từ 1,4 đến 3 lần, trung bình 2,2 lần (Finding 2). 33% thay đổi trên code log là sửa về sau, khi sự cố đã xảy ra (Finding 5). Nghĩa là log thường thiếu hoặc sai đúng lúc cần, nên người đọc phải bù bằng ngữ cảnh. |
| Beller, Spruit, Spinellis, Zaidman, *On the Dichotomy of Debugging Behavior Among Programmers*, ICSE 2018 ([PDF](https://www.spinellis.gr/pubs/conf/2018-ICSE-debugging-analysis/html/BSSZ18.pdf)) | Khảo sát 176 người, theo dõi 458 người trong IDE, phỏng vấn | Ngoài debugger, 72,2% xem log file và 71,6% dùng print statement (§3.2 SR1). Khoảng một nửa phiên debug kéo dài tối đa 40 giây và khoảng 12% kéo dài hơn 10 phút (§4.2 WR4). Người được phỏng vấn coi printf là công cụ phổ quát (§5.2). |
| Alaboudi & LaToza, *An Exploratory Study of Debugging Episodes*, arXiv 2105.02162 (bản journal ở EMSE 2023) ([arXiv](https://arxiv.org/abs/2105.02162)) | 89 episode debug từ video livestream, hơn 15 giờ | Khi xem trạng thái chương trình, dev dùng log statement 70% và breakpoint 30%. Mỗi lần xem kéo dài trung bình khoảng 53 giây, lâu nhất trong mọi hoạt động. Sau đó dev thường sửa file (65%) hoặc duyệt file (24%) (§4.2). |
| Li, Shang, Adams, Sayagh, Hassan, *A Qualitative Study of the Benefits and Costs of Logging…*, TSE 47(12) 2021 ([PDF](https://ece.uwaterloo.ca/~wshang/pubs/Heng_TSE_2020.pdf)) | Khảo sát 66 developer và 223 issue report | Log "usually the only available resource for diagnosing field failures" (§1, trích từ nguồn khác). Chi phí của log gồm lộ dữ liệu nhạy cảm của người dùng (abstract). Điều này liên quan đến việc chia sẻ dòng log. |
| Sigelman et al., *Dapper*, Google 2010 ([PDF](https://research.google/pubs/pub36356/)) | Báo cáo hệ thống | Mọi span của một trace mang chung một trace id (§2.1). Lệch đồng hồ giữa các máy được xử lý bằng thứ tự gửi/nhận RPC (§2.1). 70% span và 90% trace có ít nhất một annotation do ứng dụng ghi (§3.3), tức là log gắn với trace. UI bắt đầu bằng service và **cửa sổ thời gian**, rồi xem histogram và chọn trace mẫu (§5.2). |
| Google SRE Book, ch. 12 *Effective Troubleshooting* ([sre.google](https://sre.google/sre-book/effective-troubleshooting/)) | Sách thực hành | Quy trình: problem report → triage → examine → diagnose → test/treat. Một số lời khuyên: "what touched it last", chia để trị và bisection, tương quan không phải nhân quả, và ghi chú rõ ràng có timestamp ("Take clear notes…"). |

**[Không đọc được]** Oliner, Ganapathi, Xu, *Advances and Challenges in Log Analysis*, CACM 2012: trang CACM trả 403. Ghosh et al., *How to Fight Production Incidents?*, SoCC 2022: chỉ đọc được abstract qua trang tìm kiếm. Tôi không dùng hai nguồn này cho kết luận nào.

## 2. Vòng lặp làm việc điển hình

### 2.1 Điểm bắt đầu

| Điểm bắt đầu | Ai | Bước đầu tiên | Nguồn |
|---|---|---|---|
| Alert hoặc incident có thời điểm | SRE/on-call | Xem metric hoặc histogram trước để thấy bắt đầu từ khi nào, rồi khoanh **khoảng thời gian** | SRE ch.12 "Examine"; Dapper §5.2 (bắt đầu bằng service và cửa sổ thời gian) |
| Bug report có timestamp, đôi khi kèm log | Dev, support | Mở file, nhảy tới thời điểm đó, đọc quanh | Yuan Finding 2; lnav có phím nhảy theo thời gian (`1`–`6` nhảy theo mốc 10 phút, `0` theo ngày, `d` ±24h) ([lnav hotkeys](https://docs.lnav.org/en/latest/hotkeys.html)) |
| Thông báo lỗi hoặc từ khóa | Dev, QA | Ctrl+F hoặc `/` tìm chữ, rồi `n`/`N` | Barik §5.3.1 (Ctrl+F tìm "unexpected"); less `/`, `n`, `N` ([less(1)](https://man7.org/linux/man-pages/man1/less.1.html)) |
| Request ID, trace ID | Dev, SRE, support | Lọc hoặc tìm mọi dòng có ID đó, trên mọi file và service | Barik §5.3.1 "Correlating data"; Tempo trace-to-logs (§3) |
| Stack trace hoặc crash | Dev, QA | Nhảy tới lỗi, đọc cả khối nhiều dòng, nhảy sang code | Logcat `is:crash`, `is:stacktrace` ([Logcat docs](https://developer.android.com/studio/debug/logcat)); lnav mở source tại stack frame ("Log-oriented Debugging", [usage](https://docs.lnav.org/en/latest/usage.html)) |
| Tái hiện lỗi tại chỗ | Dev, QA | Bật log chi tiết, chạy lại, follow live | Barik §5.3.1 (Ida: bật cả loạt log trên máy mình khi tái hiện) |

### 2.2 Thu hẹp: thời gian trước hay từ khóa trước?

- Nguồn không đo thứ tự này. Từ quy trình trong SRE ch.12, UI của Dapper (§5.2) và việc Grafana mặc định hiện log volume histogram ([Explore logs, "Logs volume"](https://grafana.com/docs/grafana/latest/explore/logs-integration/)), tôi suy ra: **[Suy luận]** khi có alert, người ta bắt đầu bằng thời gian; khi có thông báo lỗi, người ta bắt đầu bằng từ khóa. Hai trục được dùng xen kẽ.
- Lọc theo level là thao tác chuẩn. Ví dụ: `:set-min-log-level` của lnav ([usage "Log level"](https://docs.lnav.org/en/latest/usage.html)), `level:` của Logcat (khớp mức đó trở lên), dropdown level của Grafana và Chrome ([Chrome console reference](https://developer.chrome.com/docs/devtools/console/reference)).
- Nhảy tới lỗi kế tiếp mà không lọc: `e`/`E` và `w`/`W` của lnav ([hotkeys](https://docs.lnav.org/en/latest/hotkeys.html)).
- Lọc thời gian bằng lệnh: `:hide-lines-before`/`:hide-lines-after` của lnav, `age:5m` của Logcat. Riêng Logcat so `age` với đồng hồ của **máy host, không phải thiết bị** ([Logcat "Special queries"](https://developer.android.com/studio/debug/logcat)).

### 2.3 Mở rộng ngữ cảnh quanh một hit

- CLI: `grep -A/-B/-C num`, các nhóm ngăn bằng `--` ([GNU grep §2.1.5](https://www.gnu.org/software/grep/manual/grep.html)). Trong less, `&pattern` chỉ hiện dòng khớp; muốn thấy ngữ cảnh thì phải bỏ filter ([less(1)](https://man7.org/linux/man-pages/man1/less.1.html)).
- lnav: `:filter-context` cùng `z`/`Z` tăng giảm từng message. Trong LOG view, ngữ cảnh "counted in whole messages, including any continuation lines" ([usage "Context Lines"](https://docs.lnav.org/en/latest/usage.html)).
- Kibana: "View surrounding documents". **Chỉ filter đã pin còn tác dụng** trong view này ([Inspect documents](https://www.elastic.co/docs/explore-analyze/discover/inspect-documents)). Mặc định `context:defaultSize` = 5 và `context:step` = 5 ([advanced settings](https://www.elastic.co/docs/reference/kibana/advanced-settings)).
- Datadog: "View in context" hiện các dòng ngay trước và sau, "even if they don't match your filter" ([Log side panel](https://docs.datadoghq.com/logs/explorer/side_panel/)).
- Grafana và Loki: "Show context". Query mặc định lấy mọi label của stream; người dùng có thể bỏ bớt label để nới rộng và chỉnh cửa sổ thời gian ([Loki query editor, Log context](https://grafana.com/docs/grafana/latest/datasources/loki/query-editor/)).
- klogg: không cần chế độ ngữ cảnh riêng. Click một dòng ở filtered view thì main view (luôn đầy đủ) nhảy tới đó ([klogg docs](https://github.com/variar/klogg/blob/master/DOCUMENTATION.md)).
- **[Suy luận]** Có hai trường phái. (a) Ngữ cảnh là một chế độ tạm, bỏ filter, như Kibana và Datadog. (b) Ngữ cảnh luôn có sẵn ở view đầy đủ, như klogg và log_nsh. Trường phái (b) tránh được "mất chỗ".

### 2.4 Nhảy giữa file và service

- Ghép nhiều file theo thời gian là nhu cầu được nêu đích danh: "take multiple log files and combine them together into a single timeline… very difficult to… go back and forth between multiple windows" (Barik §5.3.1). lnav làm sẵn: LOG view gộp mọi file theo thời gian, tên file hiện khi cuộn trái ([ui "LOG"](https://docs.lnav.org/en/latest/ui.html)).
- Trong môi trường có trace, người ta nhảy giữa log và trace bằng ID (§4).

### 2.5 So sánh run tốt và run lỗi

- Được nêu là khó: "trying to compare two similar runs can be tough" (Barik §5.3.1, Chad).
- Công cụ hỗ trợ:
  - Logcat: Split Right/Down, mỗi split có query riêng, "to help you more easily compare between two sets of logs" ([Logcat "Use Logcat in multiple windows"](https://developer.android.com/studio/debug/logcat)).
  - Honeycomb BubbleUp: chọn một vùng trên heatmap rồi so với baseline trên mọi field ([BubbleUp](https://docs.honeycomb.io/investigate/analyze/identify-outliers/)).
  - Jaeger: so sánh hai trace từ bản 1.7 ([Jaeger blog](https://medium.com/jaegertracing/trace-comparisons-arrive-in-jaeger-1-7-a97ad5e2d05d)). **[Không đọc được]** Tôi chỉ biết qua kết quả tìm kiếm, chưa đọc bài.

### 2.6 Follow live trong lúc tái hiện

- `tail -f`. Trong less, lệnh `F` cuộn tiếp và chờ dữ liệu mới, "similar to the tail -f command". `+cmd` chạy một lệnh khi mở file ([less(1)](https://man7.org/linux/man-pages/man1/less.1.html)). **[Suy luận]** Vì vậy `less +F` = mở file rồi vào `F` ngay.
- Logcat mặc định cuộn tới cuối. Click hoặc cuộn lên thì tắt, nút "Scroll to the End" bật lại. Toolbar có clear, pause và restart. Khi process chết và khởi động lại, Logcat in `PROCESS ENDED`/`PROCESS STARTED` ([Logcat](https://developer.android.com/studio/debug/logcat)).
- Grafana Live tail có Pause/Resume/Clear/Stop ([Explore logs "Live tailing"](https://grafana.com/docs/grafana/latest/explore/logs-integration/)). klogg có `f` để follow. Kết quả search chỉ tự refresh khi bật "Auto-refresh" ([klogg](https://github.com/variar/klogg/blob/master/DOCUMENTATION.md)).
- Chrome có "Preserve log" để giữ message qua các lần tải trang ([Chrome console](https://developer.chrome.com/docs/devtools/console/reference)).

## 3. Micro-action lặp lại

| Thao tác | Dạng phổ biến | Nguồn |
|---|---|---|
| Tìm và nhảy | `/re`, `n`, `N` (less, lnav, klogg) | less(1); [lnav hotkeys](https://docs.lnav.org/en/latest/hotkeys.html); klogg |
| Chỉ hiện dòng khớp | `&pattern` (less), `grep`, `:filter-in` (lnav) | less(1); [lnav Filtering](https://docs.lnav.org/en/latest/usage.html) |
| **Loại nhiễu** | `grep -v`; `&!pattern` / `^N` (less); `:filter-out`; `-tag:`, `-tag~:` (Logcat); `-url:` (Chrome); `not` (klogg); "filter out value" (Grafana, Datadog) | [grep §2.1.2](https://www.gnu.org/software/grep/manual/grep.html); less(1); lnav; [Logcat "Negation"](https://developer.android.com/studio/debug/logcat); Chrome; klogg; [Grafana "Fields"](https://grafana.com/docs/grafana/latest/explore/logs-integration/); [Datadog](https://docs.datadoghq.com/logs/explorer/side_panel/) |
| Bật/tắt filter nhanh để so | `Ctrl+F` của lnav bật/tắt mọi filter | [lnav hotkeys](https://docs.lnav.org/en/latest/hotkeys.html) |
| Ngữ cảnh | `grep -C`, lnav `z`/`Z` | §2.3 |
| Lỗi kế tiếp | lnav `e`/`E`, `w`/`W` | lnav hotkeys |
| Đánh dấu dòng | less `m<letter>` / `'<letter>`; lnav `m`, `M` (dải), `J`/`K`, `u`/`U` (nhảy mark), `c` (copy các dòng đã mark); klogg `m`, mark hiện ở filtered view | less(1); lnav hotkeys; klogg |
| Ghi chú | lnav `:comment`, `:tag`, lưu trong session; SRE khuyên ghi chú có timestamp | [lnav "Taking Notes"](https://docs.lnav.org/en/latest/usage.html); SRE ch.12 |
| Copy hoặc chia sẻ | Grafana "Copy shortlink" mở đúng dòng trong khoảng thời gian tuyệt đối; Datadog "Share Event" hoặc copy JSON | [Grafana "Copy link to log line"](https://grafana.com/docs/grafana/latest/explore/logs-integration/); Datadog |
| Truy vấn lưu hoặc lịch sử | Logcat history, sao (favorite), `name:`; lnav named search | Logcat "View query history"; lnav "Named Searches" |
| Dòng dài | less `-S` (cắt, không wrap); Logcat mặc định không wrap, có nút Soft-Wrap; Grafana có toggle wrap và prettify JSON; lnav `P` để pretty-print | less(1); Logcat; Grafana; lnav hotkeys |
| Gộp dòng lặp | Grafana dedup (None/Exact/Numbers/Signature); Chrome "Group similar messages" | Grafana; Chrome |
| Pipe | `grep … \| grep -v … \| less` | **[Suy luận]** thực hành phổ biến; không có nguồn đo |

## 4. Lần theo trace và request

| Công cụ | Cơ chế "xem mọi dòng của request/trace này" | Nguồn |
|---|---|---|
| Grafana Tempo → Loki | "Logs for this span" sinh query Loki theo trace ID (khuyến nghị mặc định) hoặc span ID. "Span start/end time shift" nới cửa sổ vì "log lines are often written slightly before or after the span boundary"; gợi ý ±2s. Label map sai thì correlation hỏng mà không báo lỗi | [Trace to logs](https://grafana.com/docs/grafana/latest/datasources/tempo/configure-tempo-data-source/configure-trace-to-logs/) |
| Grafana Explore | Data links/correlations biến một phần của dòng log thành link. Ở log details có "filter for/out value" | [Explore logs "Links", "Fields"](https://grafana.com/docs/grafana/latest/explore/logs-integration/) |
| Datadog | Tab Trace trong side panel hiện log trong trace đầy đủ. Include/exclude giá trị attribute ngay từ JSON | [Log side panel](https://docs.datadoghq.com/logs/explorer/side_panel/) |
| Kibana | Surrounding documents theo thời gian, không theo ID | §2.3 |
| Splunk `transaction` | Gom event theo giá trị field (vd. session), giới hạn bằng `maxspan`/`maxpause`/`startswith`/`endswith`, thêm `duration` và `eventcount` | [Splunk transaction](https://help.splunk.com/en/splunk-enterprise/search/spl-search-reference/9.4/search-commands/transaction) |
| lnav | `opid-field` trong log format, hoặc opid ghép từ nhiều field (vd. IP + User-Agent). TIMELINE view hiện mỗi operation, thread hoặc file như một thanh từ timestamp đầu đến cuối | [ui "TIMELINE"](https://docs.lnav.org/en/latest/ui.html) |
| Logcat | Lọc theo `process:`, `package:mine`, `tag:`. Mỗi dòng có PID-TID | [Logcat](https://developer.android.com/studio/debug/logcat) |
| Chrome DevTools | Lọc theo `url:` hoặc theo context (iframe), qua "Selected Context Only" | [Chrome console](https://developer.chrome.com/docs/devtools/console/reference) |
| Sentry | Breadcrumbs: chuỗi sự kiện dẫn tới một issue. Tìm trên `type`, `category`, `message`, `data`; lọc theo type và level; thời gian tuyệt đối hoặc tương đối | [Breadcrumbs](https://docs.sentry.io/product/issues/issue-details/breadcrumbs/) |
| Apple Console | Cmd-F trong view hiện tại; saved searches; activities | [Console guide](https://support.apple.com/guide/console/search-for-log-messages-and-activities-cnsl1012/mac). **[Không đọc được]** chi tiết toán tử (Is/Is not…): trang này không nêu |
| Dapper | Một trace id chung cho mọi span (§2.1); UI đi từ service + thời gian → histogram → trace mẫu (§5.2) | [Dapper](https://research.google/pubs/pub36356/) |

Ghi chú:

- **[Suy luận]** Mẫu chung là: chọn một giá trị ID trên một dòng → một hành động → danh sách mọi dòng có ID đó (thường lọc trên mọi file), nới thời gian một chút, rồi đọc theo thứ tự thời gian.
- Không công cụ nào ở trên bắt người dùng gõ lại ID bằng tay.
- JetBrains log viewer: **[Không đọc được]** tôi không nghiên cứu nguồn này.

## 5. Điểm đau và bằng chứng

| Điểm đau | Bằng chứng | Cách công cụ xử lý |
|---|---|---|
| Nhiễu và log quá chi tiết | "when you enable it all, it just becomes unbearable" (Barik §5.3.1) | Negation (§3), lọc theo level, dedup |
| Ghép nhiều nguồn | Vấn đề bị chấm tệ nhất (Barik §1 finding 3) | Gộp timeline (lnav LOG, Barik §5.3.1) |
| Mất chỗ hoặc mất ngữ cảnh khi lọc | Kibana và Datadog phải có chế độ ngữ cảnh riêng, bỏ filter (§2.3) | klogg và log_nsh dùng hai pane; lnav giữ dòng đã mark và có `:filter-context` |
| So sánh hai run | Barik §5.3.1 | Logcat split, Honeycomb BubbleUp, Jaeger compare |
| Stack trace nhiều dòng | lnav đếm ngữ cảnh theo message, gồm continuation (§2.3). Logcat có `is:stacktrace` | Gom continuation vào dòng cha |
| Timezone và lệch đồng hồ | Dapper §2.1; Tempo nới ±2s; Logcat `age` theo đồng hồ host | Bù bằng thứ tự nhân quả hoặc nới cửa sổ |
| File lớn | **[Suy luận]** viewer chuyên dụng ra đời vì editor thường chậm với file lớn. Không có nguồn đo trong phạm vi đã đọc | Index; xử lý theo tiến độ |
| Wrap hay cuộn ngang | Mặc định không wrap ở less `-S` và Logcat; Grafana và Logcat có toggle wrap; lnav pretty-print | Không wrap trong danh sách, xem đầy đủ ở panel chi tiết |
| Ưu tiên bàn phím | less, lnav, klogg đều dùng phím đơn kiểu vi (`/`, `n`, `N`, `m`, `e`, `f`) | Phím đơn khi không ở ô nhập |
| Việc thủ công, pattern nằm "in people's heads" | Barik §5.3.1, §8 | Highlight, mark, ghi chú |
| Chia sẻ có rủi ro dữ liệu nhạy cảm | Li et al. (abstract); Barik §1 finding 2 (scrub PII làm mất chi tiết) | Copy đúng dòng chọn, không tự gửi đi |

## 6. Implications for log_nsh UX

### 6.1 Những gì đã khớp, xếp theo tần suất (cao xuống thấp)

| # | Hành vi | Khái niệm log_nsh | Đánh giá |
|---|---|---|---|
| 1 | Tìm từ khóa rồi `n`/`N` | Search, Match, `⌘G`/`Enter` next match, Search History, Regex Switch (ADR-0004, 0012, 0019) | Khớp. Search không thay đổi Main View, giống `/` của less. |
| 2 | Lọc mà không mất chỗ, đọc ngữ cảnh quanh hit | Main View luôn đủ dòng, Bottom View/Focus Tab là danh sách đã thu hẹp, current line hai bên luôn đi theo nhau (ADR-0008, 0021) | **Khớp mạnh.** Giống hệt mô hình klogg, và tránh được việc Kibana/Datadog phải tắt filter để xem ngữ cảnh. Bằng chứng ủng hộ quyết định này. |
| 3 | Khoanh thời gian trước | Time Range, kéo trên time histogram (ADR-0017), Go to Time (`⌃G`, `-15m`), Starting Time | Khớp với SRE, Dapper và Grafana. Việc bỏ Go to Line ("people pass each other times") có cơ sở. Tuy vậy `grep -n` và stack trace có đưa số dòng, nên Go to Line vẫn có ích phần nào. **[Suy luận]** |
| 4 | Lọc theo level hoặc nhảy tới lỗi kế tiếp | Filter trên LEVEL, Level Marker, Next/Previous Error (`⌘E`/`⌘⇧E`) | Khớp. Next Warning chỉ có qua số đếm trên status bar, không có lệnh riêng (theo `palette_ui.rs`). |
| 5 | Ghép nhiều file thành một timeline | Log Space trộn theo timestamp (ADR-0006, 0022), Source Column, Log Name Column | **Khớp đúng nhu cầu số 1 trong Barik.** |
| 6 | Follow live khi tái hiện lỗi | Follow (tắt khi cuộn lên, L2), Pause, Break khi rotate hoặc reconnect, Terminal với "12 new lines in …" | Khớp và vượt Logcat: Break tương ứng `PROCESS STARTED`, Terminal nối "gây ra lỗi" với "đọc log". |
| 7 | Stack trace nhiều dòng | Continuation Line và Parent Line kế thừa giá trị (rule 19), Inspector hiện cả khối | Khớp với cách lnav đếm theo message. |
| 8 | Mark dòng, ghi chú, gom bằng chứng | Bookmark có note, `B`/`⇧B`, Target Bookmark, Next/Prev Bookmark, Copy as Markdown, Marker `M`, Text Highlight `H` | Khớp với lời khuyên ghi chú của SRE và với `m`/`c`/`:comment` của lnav. Bookmark Tab hơn lnav ở chỗ có nhiều danh sách và note. |
| 9 | Loại nhiễu theo nguồn (tag, module) | Filter với Hide Mode trên cột | Khớp một phần: chỉ áp dụng trên giá trị cột có ≤1000 giá trị khác nhau. |
| 10 | Dòng dài | Không wrap (rule 5, ADR-0002), Inspector với Pretty JSON | Khớp với less `-S`, Logcat và lnav `P`. Grafana và Logcat vẫn cho bật wrap, nên đây là đánh đổi có chủ ý. |
| 11 | Ưu tiên bàn phím | Keymap, Command Palette, phím đơn `M`/`H`/`B` | Phần lớn đã có, nhưng phím mặc định dùng `⌘`. Next/Prev Bookmark chưa có phím mặc định. |

### 6.2 Khoảng trống, xếp theo tần suất × mức quan trọng

1. **"Lần theo ID này" bằng một hành động.** Nhu cầu: tương quan theo ID (Barik #4); Grafana và Datadog filter for value; Tempo "Logs for this span"; lnav opid; Splunk transaction.
   - Vấn đề trong log_nsh: request/trace ID có cardinality cao, nên cột của nó bị dimmed "too many values" và không filter được (Filterable Column). Rule 21 bỏ menu lọc nhanh. Selection Menu chỉ có Copy/Mark/Highlight. Kết quả là người dùng phải copy ID rồi dán vào Search.
   - Đề xuất: thêm "Search for this" từ text đã chọn, hoặc từ giá trị cell kiểu ID. Lệnh này đặt Search Expression (hoặc mở một Focus Tab mới) với ID dưới dạng Phrase. Search vốn chạy trên toàn Log Space nhiều file, nên đây là cách gần với "logs for this trace" nhất mà không đổi ADR-0004.
   - Rule 21 bị phản biện bởi Grafana, Datadog và Kibana. Ít nhất cho ID, bằng chứng nghiêng về hành động một cú click.
2. **Loại nhiễu theo văn bản (negation).** Đây là thao tác phổ quát nhất trong §3 (grep, less, lnav, Logcat, Chrome, klogg, Grafana, Datadog). Ở log_nsh, rule 9 bỏ phủ định trong Search, và Hide Mode chỉ hoạt động trên cột có ít giá trị. Một dòng nhiễu chỉ nhận ra được qua MESSAGE (heartbeat, health check) thì không loại được, trừ khi viết Log Format để tách thành cột. Gợi ý: một danh sách "Hide lines containing…" trong Filter (Custom Value ở Hide Mode trên MESSAGE). Cách này có thể không đụng tới ngữ pháp Search. **[Suy luận]**
3. **So sánh run tốt và run lỗi.** Nhu cầu được nêu trong Barik #6 và được hỗ trợ bởi Logcat split, BubbleUp và Jaeger compare. log_nsh chưa có cách đặt hai Log Space (hoặc hai File View) cạnh nhau với thời gian tương đối căn từ một mốc. Các Focus Tab của một Log Space luôn cùng danh sách trước Find Filter, nên không dùng để so được. Inspector đã có Time band "từ dòng đầu", có thể là mầm cho thời gian tương đối. Tối thiểu nên có: hai tab đặt cạnh nhau, và cột hoặc chế độ thời gian tương đối tính từ dòng chọn.
4. **Ngữ cảnh trong Bottom View và dòng đã Bookmark luôn hiện.** Main View đã cho ngữ cảnh đầy đủ, nhưng còn hai mẫu khác. (a) `grep -C`, lnav `z`/`Z`, Kibana ±5: N message quanh mỗi hit ngay trong danh sách đã lọc, có vạch ngăn kiểu `--`. (b) Trong lnav và klogg, dòng đã mark luôn hiện ở filtered view dù filter loại nó. Hiện Bottom View chỉ vẽ thanh Bookmark trên Gutter của các dòng có sẵn trong danh sách. Mức ưu tiên trung bình, vì mô hình hai pane đã bù phần lớn.
5. **Phím đơn cho vòng lặp nóng.** less, lnav và klogg dùng phím đơn (`n`/`N`, `e`/`E`, `w`/`W`, `u`/`U`, `f`). log_nsh dùng `⌘G`, `⌘E`, `⌘⌥F`. Next Warning và Next/Prev Bookmark chưa có phím mặc định. Comment trong `crates/log_core/src/keymap.rs` ghi "no pair has proved itself yet"; cặp `u`/`U` của lnav là ứng viên đã được kiểm chứng. Domain đã cho phép phím không có `⌘` khi không ở ô nhập (Keymap), nên đây là việc gán mặc định, không phải đổi kiến trúc. Ưu tiên trung bình, nhưng chi phí thấp.

Khoảng trống thấp hơn:

- **Link tới một dòng để chia sẻ** (Grafana shortlink). Bookmark đã có Copy as Markdown. Một tham chiếu dạng `<file>:<Generation>:<line>@<time>` dán được vào chat là đủ cho app desktop. Cần chú ý dữ liệu nhạy cảm (Li et al.).
- **Bù lệch đồng hồ theo file.** L8 và rule 19 không chỉnh. Dapper, Tempo và Logcat cho thấy skew là thật khi ghép nhiều máy. Lựa chọn đơn giản là một offset tay cho mỗi Source File. Chỉ đáng làm khi người dùng ghép log từ nhiều Device.
- **Gộp dòng lặp và đếm** (Grafana dedup, Chrome group similar). Ít bằng chứng là thao tác hằng ngày.
- **Timeline theo ID hoặc thread** (lnav TIMELINE). Hữu ích khi đã có trace ID, nhưng phụ thuộc vào khoảng trống #1.

### 6.3 Quyết định đã có: bằng chứng ủng hộ hay thách thức

- **Không có Raw View hay Scratch (ADR-0018):** không có bằng chứng ngược lại. Barik cho thấy người ta dùng Notepad vì thiếu công cụ tốt, không phải vì cần sửa log. Scratchpad của klogg dùng để giải mã base64/JSON, việc mà Inspector Pretty đã phủ một phần.
- **Gutter chọn dòng, `M`/`H`/`B`:** ủng hộ. lnav và klogg cũng có mark trên margin và phím đơn `m`.
- **Undo thay vì confirm:** không có nguồn nào bàn trực tiếp. Phù hợp với nhịp thao tác nhanh: một nửa phiên debug kéo dài tối đa 40 giây (Beller WR4). **[Suy luận]**
- **Filter và Search chỉ thu hẹp Bottom View (ADR-0008, 0021):** ủng hộ mạnh (§6.1 #2).
- **Search text-only, không phủ định (ADR-0004, rule 9):** bị thách thức ở phần phủ định (khoảng trống #2), không ở phần text-only.
- **Không có menu lọc nhanh (rule 21):** bị thách thức cho trường hợp ID (khoảng trống #1).
- **Không chỉnh clock (L8):** bị thách thức nhẹ khi ghép nhiều Device.
