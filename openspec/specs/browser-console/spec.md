# browser-console Specification

## Purpose
Đọc Browser Console (console.*, lỗi chưa bắt, thông báo của trình duyệt) của các tab Chromium đang chạy với remote debugging thành một nguồn của Live Log Space, qua Device có Connection Type Browser.
## Requirements
### Requirement: Device Browser
Device có Connection Type Browser SHALL có host (mặc định `127.0.0.1`) và cổng remote debugging (mặc định 9222). Settings SHALL có nút "Open a browser" để app mở Chrome hoặc Edge với cổng đó và một profile riêng của app, cùng ô đường dẫn trình duyệt (mặc định là Chrome hoặc Edge tìm thấy trên máy). Profile riêng SHALL được giữ giữa các lần chạy app. Thoát app SHALL NOT đóng trình duyệt mà app đã mở. Kết nối lần sau SHALL dùng lại trình duyệt đang chạy ở cổng đó. Chỉ trình duyệt Chromium được hỗ trợ. Trình duyệt khác trả lời ở cổng đó SHALL được báo là không hỗ trợ.

#### Scenario: Người dùng tự mở trình duyệt
- **WHEN** Edge đang chạy với `--remote-debugging-port=9222`, và người dùng double click Device "edge-local" (`127.0.0.1:9222`)
- **THEN** tab của "edge-local" hiện danh sách các tab đang mở của Edge

#### Scenario: App mở trình duyệt
- **WHEN** không có trình duyệt nào ở cổng 9222, và người dùng bấm "Open a browser" trong Settings của "chrome-dev"
- **THEN** Chrome mở với cổng 9222 và profile riêng của app, rồi "chrome-dev" kết nối được

#### Scenario: Thoát app
- **WHEN** Chrome do app mở đang chạy, và người dùng thoát app
- **THEN** Chrome vẫn mở, và lần sau mở app thì "chrome-dev" kết nối lại vào chính Chrome đó

### Requirement: Chọn tab để đọc
Tab của Device Browser đã kết nối SHALL hiện danh sách tab đang mở của trình duyệt, mỗi dòng có tiêu đề và URL, cùng service worker và shared worker được liệt kê riêng. Người dùng SHALL tick tab rồi Follow vào một Live Log Space (mới, đặt tên theo Device, hoặc một Live Log Space đang mở của cùng Device), hoặc gõ một URL Pattern. URL Pattern SHALL theo mọi tab có URL khớp, kể cả tab mở sau khi thêm. Danh sách SHALL tự cập nhật khi tab được mở, đóng hay chuyển trang.

#### Scenario: Tick một tab
- **WHEN** người dùng tick tab `http://localhost:3000/cart` rồi Follow
- **THEN** Live Log Space "chrome-dev" có nguồn `chrome-dev › localhost:3000/cart`

#### Scenario: URL Pattern
- **WHEN** người dùng thêm URL Pattern `localhost:3000/*`, rồi mở thêm tab `http://localhost:3000/checkout`
- **THEN** tab mới thành một nguồn của Log Space mà người dùng không phải làm gì thêm

### Requirement: Một dòng của Browser Console
Browser Console SHALL gồm các lời gọi `console.*`, lỗi chưa bắt, promise bị reject mà không ai xử lý, và thông báo của chính trình duyệt (lỗi mạng, CSP, deprecation, intervention). Request mạng SHALL NOT là dòng. Mỗi dòng SHALL được đọc bằng Log Format có sẵn "Browser Console":
- TIMESTAMP: thời điểm trình duyệt ghi nhận.
- LEVEL: `debug`/`verbose` thành DEBUG, `log`/`info` thành INFO, `warning` thành WARN, `error` thành ERROR.
- MODULE: `file:line` của nơi gọi.
- MESSAGE: các tham số nối lại trên một dòng theo dạng preview của DevTools, không mở rộng object.

Stack trace của lỗi SHALL là Continuation Lines của dòng đó. Iframe và dedicated worker của một tab SHALL thuộc cùng nguồn với tab.

#### Scenario: console.warn có object
- **WHEN** trang gọi `console.warn("cart", {id: 7, items: [1,2]})` ở `app.js:42`
- **THEN** có một dòng LEVEL WARN, MODULE `app.js:42`, MESSAGE `cart {id: 7, items: Array(2)}`

#### Scenario: Lỗi chưa bắt
- **WHEN** trang ném `TypeError: x is undefined` không ai bắt
- **THEN** có một dòng LEVEL ERROR với thông báo lỗi, và mỗi khung của stack là một Continuation Line

#### Scenario: Request mạng thành công
- **WHEN** trang tải `/api/cart` thành công
- **THEN** không có dòng nào cho request đó

### Requirement: Chuyển trang, đóng tab và nối lại
Reload hoặc chuyển trang trong một tab đang đọc SHALL vẽ một Break ("reloaded" hoặc "navigated to <url>"), số dòng SHALL chạy tiếp và SHALL NOT bắt đầu Generation mới. Tên nguồn SHALL giữ nguyên. Đóng tab SHALL làm nguồn thành Gone. Mất kết nối tới trình duyệt SHALL vẽ Break "disconnected" như mọi Device, và SHALL NOT làm nguồn thành Gone. Khi nối lại được, hoặc khi mở lại app, mỗi nguồn SHALL tìm lại tab theo URL (URL Pattern thì theo pattern). Chưa có tab nào khớp thì nguồn SHALL chờ, giữ các dòng đã có, và tự đọc khi có tab khớp. Browser Console SHALL tự nối lại khi mở app mà không cần người dùng bấm gì.

#### Scenario: Reload
- **WHEN** người dùng reload tab `localhost:3000/cart`
- **THEN** có Break "reloaded", và các dòng sau đó nối tiếp số dòng trước

#### Scenario: Trình duyệt khởi động lại
- **WHEN** Chrome bị đóng rồi mở lại, và tab `localhost:3000/cart` được mở lại
- **THEN** nguồn `chrome-dev › localhost:3000/cart` có Break "disconnected", rồi đọc tiếp từ tab mới

#### Scenario: Đóng tab
- **WHEN** người dùng đóng tab `localhost:3000/cart` mà trình duyệt vẫn chạy
- **THEN** nguồn đó thành Gone, các dòng của nó còn cho tới khi tab cuối của Log Space đóng

### Requirement: Browser Console luôn đọc khi tab mở
Live Log Space có Browser Console SHALL đọc liên tục khi còn một tab của nó đang mở, kể cả khi tab đó không được hiện. Nó SHALL NOT thành Warm hay Dormant, SHALL hiện dấu Watch với tooltip giải thích, SHALL NOT có công tắc Watch và SHALL NOT tính vào giới hạn 3 tab Watch. Mỗi nguồn Browser Console SHALL có Live Window và Clear như Remote Command. Dòng ra khỏi Live Window SHALL mất hẳn, và SHALL NOT có Load more hay Open in full.

#### Scenario: Chuyển sang tab khác
- **WHEN** tab "chrome-dev" đang đọc `localhost:3000/cart`, và người dùng chuyển sang tab "api-prod"
- **THEN** các dòng console mới vẫn được nhận, và tab "chrome-dev" hiện dấu Watch

#### Scenario: Clear
- **WHEN** người dùng chọn Clear trong "chrome-dev"
- **THEN** các dòng đã nhận bị bỏ khỏi view, và các dòng mới tiếp tục được nhận

### Requirement: Không trộn Device
Live Log Space có nguồn Browser Console SHALL chỉ nhận nguồn của cùng Device Browser đó, như mọi Live Log Space của một Device. Tab của Device Browser khác, file local hay Remote File SHALL được thêm vào Live Log Space khác.

#### Scenario: Thêm tab của trình duyệt khác
- **WHEN** "chrome-dev" đang đọc tab của `127.0.0.1:9222`, và người dùng muốn Follow một tab của "edge-local"
- **THEN** "chrome-dev" hiện mờ với lý do "listens to chrome-dev only"

### Requirement: Quyền của agent với Browser Console
Agent có quyền đọc SHALL đọc được các dòng của Browser Console như mọi nguồn khác. Kết nối tới Device Browser, mở trình duyệt hay thêm tab và URL Pattern SHALL cần "Allow devices" và "Agents may use this Device", như mọi Device. Không mức quyền nào SHALL cho agent chạy JavaScript trong một tab.

#### Scenario: Agent đọc lỗi JS
- **WHEN** MCP Server đang bật, và agent gọi `search_rows` với LEVEL ERROR trong "chrome-dev"
- **THEN** agent nhận các dòng lỗi của Browser Console như dòng của mọi nguồn khác
