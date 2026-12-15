## Why

Với ứng dụng web, nhiều log quan trọng chỉ nằm trong tab Console của DevTools: lỗi JavaScript, promise bị reject mà không ai bắt, lỗi CSP, request bị chặn. Những dòng đó không vào file nào, nên app không đọc được. Người dùng phải đặt DevTools cạnh app và mất Filter, Search, Marker và timeline chung với log của backend. Chrome và Edge đã có Chrome DevTools Protocol (CDP) để đọc đúng những dòng này từ bên ngoài.

Khi thiết kế, hai quy tắc chung về Device cũng được chốt (xem CONTEXT.md):
- Chỉ SSH và ADB có Device Files và Device Shell.
- Terminal chỉ có ở Live Log Space theo một Device SSH hoặc ADB.

Spec device-connection hiện vẫn cho Serial và Telnet một Shell và một Device Files, và code vẫn cho Terminal Command chạy trên Telnet. Change này sửa các chỗ đó cùng lúc với việc thêm Browser.

## What Changes

- Thêm Connection Type **Browser**: một trình duyệt Chromium (Chrome, Edge, Brave) được kết nối qua `host:port` của cổng remote debugging, bằng CDP. Có hai cách:
  - Người dùng tự mở trình duyệt với `--remote-debugging-port`.
  - App mở Chrome hoặc Edge với cổng đó và một profile riêng của app. Profile này được giữ giữa các lần chạy, và thoát app thì trình duyệt vẫn chạy.
- Thêm **Browser Console**, thứ được đọc từ mỗi tab của trình duyệt:
  - Gồm các lời gọi `console.*`, lỗi chưa bắt, promise bị reject, và thông báo của chính trình duyệt (lỗi mạng, CSP, deprecation, intervention). Không gồm request mạng.
  - Mỗi tab là một nguồn, gộp cả iframe và dedicated worker của nó, tên `<device> › <host/path>`.
  - Log Format có sẵn với TIMESTAMP, LEVEL, MODULE (`file:line`) và MESSAGE. Stack trace của lỗi là Continuation Lines.
- Tab của Device Browser hiện danh sách tab đang mở để tick và Follow, hoặc một **URL Pattern** (ví dụ `localhost:3000/*`) tự theo cả các tab mở sau đó.
- Reload hoặc chuyển trang thì vẽ Break, số dòng chạy tiếp và không tạo Generation mới. Đóng tab thì nguồn thành Gone.
- Mất kết nối, trình duyệt khởi động lại, hay mở lại app thì mỗi nguồn tìm lại tab theo URL. Chưa có tab nào khớp thì nguồn chờ và giữ các dòng đã có. Browser Console tự nối lại khi mở app, khác với Local Command.
- Live Log Space có Browser Console luôn đọc khi còn một tab của nó đang mở (ngoại lệ của rule 44, ADR-0026). Có Live Window và Clear.
- Device Browser không có Device Files, Device Shell hay Terminal.
- **BREAKING** (chỉ với spec; code chưa làm Serial và Telnet):
  - Serial và Telnet không còn Device Shell.
  - Phần "chọn thứ để đọc" của Serial (cổng) và Telnet (Log Command) không còn gọi là Device Files nữa.
  - Terminal Command chỉ chạy trên SSH và ADB. Code hiện vẫn cho chạy trên Telnet.
- Agent đọc Browser Console với quyền đọc. Kết nối tới Device Browser cần "Allow devices" và "Agents may use this Device", như mọi Device khác.

## Capabilities

### New Capabilities
- `browser-console`: Connection Type Browser, CDP, chọn tab và URL Pattern, nội dung và cột của dòng, Break khi chuyển trang, Gone, nối lại theo URL, luôn đọc khi tab mở, Live Window và Clear, trình duyệt do app mở, và quyền của agent.

### Modified Capabilities
- `device-connection`:
  - Chọn Connection Type có thêm Browser.
  - Shell và dock Files/Transfers chỉ có với SSH và ADB.
  - Device Files chỉ có với SSH và ADB. Serial, Telnet và Browser có phần "chọn thứ để đọc" riêng.
  - Double click mở phần đó với các kiểu không có Shell.
  - Test có thêm Browser.
- `terminal`: Terminal chỉ có ở Live Log Space theo một Device SSH hoặc ADB. Terminal Command chỉ chạy trên SSH và ADB.

## Impact

- `log_core`:
  - Thêm module `cdp`: HTTP GET `/json/version` tự viết trên `tokio::net`, một WebSocket tới browser endpoint qua `tokio-tungstenite` (phụ thuộc mới, không TLS), và `Target.*` với session phẳng (`flatten`).
  - Thêm `BrowserConsoleSource: LineSource` và Log Format "Browser Console" có sẵn.
- `log_nsh`:
  - `device::Kind::Browser` và Settings của nó: host, cổng, nút mở trình duyệt, đường dẫn trình duyệt, profile.
  - Panel danh sách tab, `SourceSpec::BrowserTab { device, url }` và `SourceSpec::UrlPattern { device, pattern }`.
  - Sửa `live/watch.rs`, `disk_sweep.rs`, `space_cleanup.rs` và `mcp/groups.rs` cho loại nguồn mới.
  - Bỏ Shell khỏi Serial và Telnet.
  - `commands/model.rs`: Terminal Command chỉ chạy trên SSH và ADB.
- Glossary đã cập nhật trong CONTEXT.md (Browser, Browser Console, URL Pattern, Device, Connect, Device Files, Device Shell, Terminal, Gone, Break, Live Window, rule 44). ADR-0026 đã ghi ngoại lệ.
- Change này nên archive **sau** `local-command`, vì cả hai cùng sửa requirement "Terminal chỉ có ở Live Log Space có Device".
