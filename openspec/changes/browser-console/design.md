## Context

App đã có các Connection Type SSH (đã làm), ADB, Serial và Telnet (đang greyed: `Kind::built()` false). Một Device được giữ trong `devices.json`, nguồn live được lưu bằng `SourceSpec`, và mọi nguồn live là một `LineSource` gửi `SourceEvent` (Tail, Append, Break, Status).

Chrome DevTools Protocol (CDP) là giao thức JSON qua WebSocket mà DevTools dùng:
- `GET http://host:port/json/version` trả `webSocketDebuggerUrl` của browser endpoint.
- Trên endpoint đó, `Target.setDiscoverTargets` báo tab được mở, đóng và đổi URL. `Target.attachToTarget { flatten: true }` mở một session cho từng tab trên cùng kết nối.
- Trong session của tab: `Runtime.enable` cho `Runtime.consoleAPICalled` và `Runtime.exceptionThrown`, `Log.enable` cho `Log.entryAdded`.

Từ Chrome 136, cờ remote debugging bị bỏ qua với profile mặc định, nên app phải mở trình duyệt với `--user-data-dir` riêng.

`log_core` chưa có WebSocket hay HTTP client. Remote Command và Remote Cache là khuôn mẫu cho một nguồn không có file để đọc bù.

## Goals / Non-Goals

**Goals:**
- Đọc Browser Console của Chrome, Edge và Brave trên máy này hoặc qua `host:port` bất kỳ.
- Một kết nối cho mọi tab của một trình duyệt.
- Dòng có đủ TIMESTAMP, LEVEL, MODULE và MESSAGE mà không cần người dùng viết Log Format.
- Sửa spec và code để Shell, Device Files và Terminal Command chỉ dành cho SSH và ADB.

**Non-Goals:**
- Firefox (WebDriver BiDi) và Safari.
- Chạy JavaScript trong tab, Device Shell hay Terminal cho Browser.
- Request mạng, performance, hay mở rộng object trong MESSAGE.
- Tự lập SSH tunnel tới trình duyệt ở máy khác.

## Decisions

### 1. Một WebSocket tới browser endpoint, session phẳng cho từng tab

Kết nối `webSocketDebuggerUrl` của trình duyệt, gọi `Target.setDiscoverTargets { discover: true }` để danh sách tab tự cập nhật, rồi `Target.attachToTarget { targetId, flatten: true }` cho mỗi tab đang đọc. Trong session của tab, gọi `Target.setAutoAttach { autoAttach: true, flatten: true, waitForDebuggerOnStart: false }` để nhận cả iframe ngoài tiến trình và dedicated worker. Các session con này gộp vào nguồn của tab.

*Phương án khác*: một WebSocket cho mỗi tab, lấy từ `/json/list`. Bị loại vì không có sự kiện tab mở hay đóng, phải poll, và tốn nhiều kết nối.

### 2. Phụ thuộc: `tokio-tungstenite` không TLS, HTTP GET tự viết

`tokio-tungstenite` với `default-features = false, features = ["connect"]` chỉ dùng cho `ws://`. Lệnh `GET /json/version` duy nhất được viết tay trên `tokio::net::TcpStream`: một request HTTP/1.1 rồi đọc body theo `Content-Length`.

*Phương án khác*: `reqwest` hoặc `hyper`. Bị loại vì quá nặng cho một request trên loopback.

### 3. Từ sự kiện CDP thành dòng

| Sự kiện | LEVEL | MODULE | MESSAGE |
|---|---|---|---|
| `Runtime.consoleAPICalled` | theo `type` (debug→DEBUG, log/info→INFO, warning→WARN, error/assert→ERROR) | `url:line` của khung đầu `stackTrace` | các `args` nối bằng khoảng trắng, mỗi arg theo `preview` hoặc `description` |
| `Runtime.exceptionThrown` | ERROR | `url:line` của `exceptionDetails` | `exception.description` (dòng đầu); "Uncaught (in promise)" khi là rejection |
| `Log.entryAdded` | theo `level` | `url:line` nếu có | `text`, kèm `source` (network, security, deprecation, intervention…) |

Các khung còn lại của stack (từ `stackTrace` hoặc phần sau dòng đầu của `description`) là Continuation Lines. Dòng được ghi thành text có tab ngăn cách: `<ISO time>\t<LEVEL>\t<url:line>\t<message>`. Log Format có sẵn "Browser Console" chỉ cắt theo tab, nên Parsed View vẫn hiện đúng text đã lưu (ADR-0007). Placeholder `%s`, `%d`, `%o` trong arg đầu được thay như DevTools làm.

### 4. Break khi chuyển trang, không phải Generation

`Runtime.executionContextsCleared` của main frame xảy ra khi reload hoặc chuyển trang, nên đó là lúc vẽ Break. URL lúc đó (lấy từ `Target.targetInfoChanged`) bằng URL cũ thì ghi "reloaded", khác thì ghi "navigated to <url>". `pushState` của SPA không xoá context nên không có Break, nhưng URL mới nhất vẫn được ghi lại để dùng khi nối lại.

### 5. Nhận ra tab khi nối lại

`SourceSpec::BrowserTab { device, url }` lưu URL lúc Follow (để đặt tên) và URL mới nhất (để tìm lại). `SourceSpec::UrlPattern { device, pattern }` dùng `globset` trên `host/path`, bỏ scheme và fragment. Sau khi nối lại, mỗi `BrowserTab` lấy tab đầu tiên có URL khớp URL mới nhất mà chưa nguồn nào lấy. Không có tab khớp thì nguồn ở trạng thái chờ và giữ các dòng cũ.

Nếu `Runtime.enable` gửi lại các message đã có trước đó, các message có timestamp không mới hơn dòng cuối của nguồn sẽ bị bỏ để không lặp dòng.

### 6. Luôn đọc, Live Window và Remote Cache như Remote Command

`BrowserConsoleSource` ghi dòng vào Remote Cache, theo Live Window và Clear của Remote Command, và được `live/watch.rs` xếp cùng nhóm "luôn đọc khi tab mở" với Remote Command và Local Command (ADR-0026).

### 7. Mở trình duyệt từ app

Tìm Chrome rồi Edge ở các đường dẫn chuẩn:
- macOS: `/Applications/Google Chrome.app`, `/Applications/Microsoft Edge.app`.
- Windows: `%ProgramFiles%` và `%LocalAppData%` cho `chrome.exe` và `msedge.exe`.

Ô đường dẫn trong Settings ghi đè lựa chọn này. App chạy trình duyệt với `--remote-debugging-port=<port> --user-data-dir=<data>/browser-profiles/<device-id> --no-first-run --no-default-browser-check`, **tách khỏi** app: không vào process group hay Job Object của app, để thoát app không đóng trình duyệt.

### 8. Kiểm Chromium

Trường `Browser` của `/json/version` phải bắt đầu bằng `Chrome/`, `HeadlessChrome/`, `Edg/` hoặc là Brave (`Chrome/` cùng `User-Agent` của Brave). Không khớp thì báo "Only Chromium browsers (Chrome, Edge, Brave) are supported".

### 9. Chỉ SSH và ADB có Shell, Device Files và Terminal Command

- `Kind` có các hàm năng lực `has_shell()`, `has_files()` và `runs_commands()`, đúng với SSH và ADB. Tab Device, Terminal và dock Commands dùng các hàm này thay vì so sánh từng `Kind`.
- `commands/model.rs`: `types` rỗng nghĩa là `[Ssh, Adb]`. Test ở dòng 498 (Telnet) đổi lại cho đúng.

## Risks / Trade-offs

- [Cổng CDP mở là toàn quyền điều khiển trình duyệt] → app không bao giờ gửi `Runtime.evaluate` hay lệnh nào thay đổi trang. Trình duyệt do app mở chỉ nghe `127.0.0.1`. Settings ghi rõ rủi ro khi host không phải loopback.
- [Không dùng được profile mặc định của người dùng, vì Chrome 136+] → profile riêng được giữ lại, người dùng đăng nhập một lần. Ghi rõ trong Settings.
- [Trang in rất nhiều console làm ngập app] → Live Window và gửi theo lô như Remote Command. Preview chỉ lấy những gì CDP đã cắt sẵn.
- [`Runtime.enable` làm trang chậm đi một chút] → chỉ bật cho tab đang đọc, không bật cho mọi tab trong danh sách.
- [Thứ tự sự kiện giữa các session con (worker, iframe) không theo thời gian] → dòng được xếp theo TIMESTAMP trên timeline gộp như mọi nguồn khác.
- [Hai change cùng sửa requirement Terminal] → archive `local-command` trước. Delta của change này đã gộp cả câu của `local-command`.

## Kết quả của spike (task 2.1)

Chạy `examples/cdp_spike.rs` với Chrome 159 (headless, profile tạm, macOS) trên một trang có `console.log/warn/error`, iframe `srcdoc`, dedicated worker, promise bị reject, lỗi chưa bắt, `pushState`, reload và chuyển trang:

- **`Runtime.enable` gửi lại message cũ**, cả `consoleAPICalled` lẫn `exceptionThrown`, và chúng đến **trước** câu trả lời của lệnh. `Log.enable` không gửi lại `Log.entryAdded` nào trong lần thử. Vậy Follow một tab cũng lấy được lịch sử gần đây của nó, và bộ lọc trùng theo timestamp ở quyết định 5 là cần.
- **Reload**: `Runtime.executionContextsCleared` của main frame đến **hai lần** cách nhau vài mili giây (4 ms), với `Target.targetInfoChanged` (URL không đổi) ở giữa. **Chuyển trang**: clear, `targetInfoChanged` với URL mới, clear lần hai (cách nhau 5 ms). Thứ tự giữa clear và `targetInfoChanged` không cố định, nên nguồn xử lý cả hai thứ tự, và hai clear cách nhau dưới 50 ms được tính là một lần (không thì chuyển trang vẽ thêm một Break "reloaded").
- **`pushState`** chỉ gây `targetInfoChanged`, không có clear, đúng như quyết định 4.
- **iframe cùng tiến trình** (`srcdoc`): console của nó đến thẳng trên session của tab, không cần session con. **Dedicated worker**: có session riêng qua `setAutoAttach`, và mỗi `console.log` của worker còn đến thêm một lần nữa dưới dạng `Log.entryAdded` với `source: worker` trên session của tab. Dòng đó bị bỏ để mỗi lời gọi chỉ có một dòng.
- `lineNumber` của CDP đếm từ 0; MODULE ghi từ 1.
- Chưa thử: iframe khác origin chạy ngoài tiến trình, Edge và Brave.

## Open Questions

- Edge trên Windows (task 7.2): thứ tự sự kiện và đường dẫn tìm trình duyệt chưa kiểm.
