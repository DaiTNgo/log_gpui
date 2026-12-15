## 1. Năng lực theo Connection Type

- [ ] 1.1 Thêm `Kind::Browser` (label "Browser", word "browser", help, icon trong dock). `Kind::ALL` có 5 kiểu. Đọc `devices.json` cũ vẫn bình thường
- [ ] 1.2 Thêm `has_shell()`, `has_files()` và `runs_commands()`, chỉ đúng với SSH và ADB. Tab Device, Terminal và dock Commands dùng các hàm này
- [ ] 1.3 `commands/model.rs`: `types` rỗng là `[Ssh, Adb]`, Serial, Telnet và Browser không bao giờ chạy lệnh. Sửa test ở dòng 498 và thêm test cho danh sách "Run on"
- [ ] 1.4 Terminal chỉ có khi Live Log Space theo một Device có `has_shell()`. Chạy các test hiện có của Terminal

## 2. Spike CDP

- [ ] 2.1 Ví dụ nhỏ (`examples/cdp_spike.rs`) với Chrome chạy `--remote-debugging-port=9222 --user-data-dir=<tmp>`: đọc `/json/version`, kết nối WebSocket, `setDiscoverTargets`, attach một tab với `flatten`, bật Runtime và Log, in mọi sự kiện console. Ghi vào design.md: `Runtime.enable` có gửi lại message cũ không, thứ tự `executionContextsCleared` và `targetInfoChanged` khi reload và khi chuyển trang, và sự kiện của iframe và worker qua `setAutoAttach`

## 3. Kết nối CDP trong log_core

- [ ] 3.1 Thêm `tokio-tungstenite` (không TLS) vào `log_core/Cargo.toml`. Module `cdp`: GET `/json/version` tự viết, kiểm Chromium (design 8), WebSocket, gửi lệnh có `id` và chờ kết quả, chia sự kiện theo `sessionId`
- [ ] 3.2 `BrowserHub` cho mỗi Device Browser: một kết nối, danh sách tab cập nhật theo `Target.*`, attach và detach theo nguồn đang đọc. Mất kết nối thì thử lại với backoff như `supervise`
- [ ] 3.3 Unit test với một server WebSocket giả trong test: lệnh và kết quả, sự kiện của hai session, tab mở và đóng

## 4. BrowserConsoleSource

- [ ] 4.1 Đổi sự kiện thành dòng theo bảng ở design 3, gồm format preview, placeholder `%s %d %o`, và stack thành Continuation Lines. Unit test cho từng loại sự kiện từ JSON mẫu
- [ ] 4.2 Log Format có sẵn "Browser Console" cắt theo tab. Kiểm Parsed View hiện TIMESTAMP, LEVEL, MODULE và MESSAGE
- [ ] 4.3 Break "reloaded" và "navigated to <url>" khi `executionContextsCleared` của main frame. Không có Generation mới. `pushState` chỉ cập nhật URL mới nhất
- [ ] 4.4 Tab đóng thì Gone. Mất kết nối thì Break "disconnected". Nối lại thì tìm tab theo URL mới nhất (design 5), chờ nếu chưa có, và bỏ dòng trùng theo timestamp
- [ ] 4.5 Remote Cache, Live Window và Clear như Remote Command

## 5. log_nsh

- [ ] 5.1 `SourceSpec::BrowserTab { device, url, last_url }` và `SourceSpec::UrlPattern { device, pattern }`. Tên `<device> › <host/path>`. Xử lý trong `live/mod.rs`, `live/watch.rs` (luôn đọc), `disk_sweep.rs`, `space_cleanup.rs` và `mcp/groups.rs`
- [ ] 5.2 Settings của Device Browser: host, cổng, đường dẫn trình duyệt, "Open a browser", ghi chú về profile riêng và về host không phải loopback. Test của Device: phiên bản trình duyệt, `host:port` và số tab
- [ ] 5.3 Mở trình duyệt: tìm đường dẫn (design 7), spawn tách khỏi app, profile ở `<data>/browser-profiles/<device-id>`, rồi chờ cổng trả lời
- [ ] 5.4 Tab của Device Browser: danh sách tab và worker cập nhật trực tiếp, tick, ô URL Pattern, chọn Log Space và Follow. Không có Shell, dock hay Transfers
- [ ] 5.5 Tab Serial và Telnet: bỏ Shell, phần chọn thứ để đọc chiếm cả tab (code còn greyed, nên chỉ cần layout không đưa Shell ra)
- [ ] 5.6 Mở lại app: Browser Console tự nối lại, khác với Local Command

## 6. Agent

- [ ] 6.1 Kết nối Device Browser, "Open a browser", thêm tab và URL Pattern cần "Allow devices" và "Agents may use this Device". Đọc dòng chỉ cần quyền đọc
- [ ] 6.2 Test: không tool hay Command nào gửi `Runtime.evaluate` hay chạy JavaScript trong tab

## 7. Kiểm tra

- [ ] 7.1 Test tích hợp có điều kiện (chỉ chạy khi có biến môi trường trỏ tới Chrome): mở một trang HTML có `console.log`, `console.error` và một lỗi chưa bắt, kiểm các dòng, LEVEL, MODULE và stack
- [ ] 7.2 Chạy GUI thử với Edge trên Windows: Follow theo URL Pattern, reload, đóng tab, khởi động lại trình duyệt, và mở lại app
