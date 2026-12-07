## 1. Giai đoạn 0: spike nsh Rust (cổng go/no-go)

Đã làm trên các branch `worktree-agent-afad5f5deed4632f2` (baseline GPUI), `worktree-agent-aea813594b57e8149` (spike `mixed`/TSX, không còn dùng) và `worktree-agent-aed6504367915b2df` (spike `rust`). Chưa merge vào branch này, nên chưa tick. Kết quả: `spike-results/`.

- [ ] 1.1 Cài CLI `nsh` ≥ 0.8.1 và dựng `spikes/nsh_grid_rust` bằng `nsh init --template rust`, ngoài workspace chính. Ghi lại cargo thường có đủ không.
- [x] 1.2 Đo baseline GPUI bằng `examples/perf_probe.rs --frames`, bản release, file 3.000.000 dòng.
- [ ] 1.3 Lưới log bằng `virtual_list` Rust trên 3M dòng, có Syntax Color, một Highlight và Search. Đo Page Down, nhảy xa, kéo thanh cuộn.
- [ ] 1.4 Histogram 2.000 cột bằng custom draw: hover và kéo chọn khoảng thời gian.
- [ ] 1.5 Phím tắt toàn cục, focus giữa ô nhập và lưới, IME tiếng Việt (mô phỏng).
- [ ] 1.6 Indexing ở thread nền, tiến độ về UI qua signal. `russh` chạy cùng app.
- [ ] 1.7 `nsh check`, `nsh test` và `nsh package` chạy được trên macOS.
- [ ] 1.8 Đo lưới log trong cửa sổ thật có paint, cùng một cách đo cho GPUI và nsh. Tìm nguyên nhân các khung 20–44 ms thỉnh thoảng xuất hiện. Kiểm độ chính xác pixel ở cuối list 3M dòng.
- [ ] 1.9 Kiểm tay IME tiếng Việt thật (Telex/VNI) trong ô Search, phím lặp của OS, kéo thanh cuộn thật.
- [ ] 1.10 Dựng thử trong Rust: cột co giãn bằng kéo chuột, cuộn ngang theo dòng dài nhất, chọn văn bản nhiều dòng và copy, menu chuột phải, menu bar, dialog mở file, thả file.
- [ ] 1.11 Quyết định `russh` + RSA: patch `quickjs-jit-stdlib` (script `bench/make-qjs-patch.sh`, phải chạy trước lệnh cargo đầu tiên, cả trên CI), bỏ RSA, hoặc tách SSH ra process riêng. Kiểm authentication, channel và sftp.
- [ ] 1.12 Build và test trên CI macOS và Windows (và Linux best effort).
- [ ] 1.13 Ghi kết quả và quyết định GO/NO-GO vào `docs/adr/` theo cổng ở design.md D1: "Giao diện viết bằng Rust trên Native Shell thay cho GPUI". NO-GO thì dừng change tại đây.

## 2. Giai đoạn 1: workspace và `log_core`

Đã merge. 2.7: phần test tự động đã chạy xanh (237 + 20 test của `log_core`, 45 binary của `log_gpui`); phần mở app thủ công còn lại.

- [x] 2.1 Chuyển repo thành workspace Cargo: `crates/log_core`, `crates/log_gpui`. Giữ `cargo build`/`cargo test` và CI chạy như cũ.
- [x] 2.2 Thay `gpui::SharedString` bằng kiểu `Text` (`SmolStr`) của lõi. Chuyển đổi ở biên `log_gpui`.
- [x] 2.3 Bỏ `gpui::Keystroke`/`Modifiers` khỏi `keymap.rs`: giữ `Shortcut` trong lõi, chuyển `from_keystroke`/`keystroke` sang `log_gpui`.
- [x] 2.4 Bỏ `Pixels` và `IconName` khỏi `column.rs`. Bỏ `Rope` của `gpui-component` khỏi `raw_view.rs`. Chuyển `theme.rs` sang `log_gpui`.
- [x] 2.5 Chuyển các module không UI sang `log_core`.
- [x] 2.6 Thêm kiểm tra CI: `cargo tree -p log_core` không chứa `gpui`/`nsh`.
- [ ] 2.7 Chạy test của các module đã chuyển. Mở app GPUI, mở một Log Space, lọc, tìm và xem Raw View để xác nhận không đổi hành vi (phần thủ công do người làm).

## 3. Giai đoạn 2: view-model Rust không UI

- [ ] 3.1 Lập bảng ánh xạ: mỗi màn hình hoặc `Entity` GPUI trong `src/app` và `src/ui` sang view-model đích trong `log_core::ui_model`. Lập danh sách 76 file test dùng `VisualTestContext`/`TestAppContext` và test thay thế cho từng file.
- [ ] 3.2 View-model cửa sổ, sidebar, Project và tab (`tabs.rs`, `spaces.rs`, `projects.rs`, `persist.rs`). Chuyển test tương ứng.
- [ ] 3.3 View-model Parsed View và Raw View (`raw.rs`, `raw_list.rs`, `selection.rs`, `text_select.rs`, `marking.rs`). Chuyển test.
- [ ] 3.4 View-model Filter, Search và Highlight (`filter.rs`, `search.rs`, `highlights.rs`, `go_to.rs`). Chuyển test.
- [ ] 3.5 View-model Time Histogram. Chuyển test.
- [ ] 3.6 View-model Focus Pane, Floating Panel và context sidebar (`focus.rs`, `focus_window.rs`, `panels.rs`). Chuyển test.
- [ ] 3.7 View-model Live, Remote, Remote Picker, dialog Server, Quick Connect, SSH import. Chuyển test.
- [ ] 3.8 View-model Settings, Log Format editor, columns, Command Palette, keymap. Chuyển test.
- [ ] 3.9 Lớp GPUI chỉ còn đọc view-model và gọi lệnh. Xác nhận không còn test logic nào dùng `VisualTestContext`.

## 4. Giai đoạn 3: giao diện Rust trên nsh

- [ ] 4.1 Tạo crate `crates/log_nsh` (app nsh template `rust`, `nsh.json`). Ghim phiên bản trong `Cargo.lock`/`nsh.lock`. Thêm `nsh check` vào CI. Áp dụng quyết định russh ở 1.11.
- [ ] 4.2 Cầu nối view-model và signal: view-model chạy ở thread nền hoặc engine thread tuỳ việc, kết quả về UI qua channel đọc bởi task (signal chỉ dùng được ở engine thread). Mỗi tab giải phóng view-model ngay khi đóng.
- [ ] 4.3 Theme: ánh xạ theme dark hiện tại, màu Syntax Color và Highlight sang style của nsh.
- [ ] 4.4 Cửa sổ, thanh tiêu đề, sidebar, Project và tab. Đọc session của bản GPUI.
- [ ] 4.5 Parsed View và Raw View bằng `virtual_list`: cột, tô màu, chọn văn bản, cuộn ngang, Marker.
- [ ] 4.6 Time Histogram bằng custom draw.
- [ ] 4.7 Filter, Search, Highlight, phrase chips và Go To.
- [ ] 4.8 Focus Pane, Floating Panel và context sidebar.
- [ ] 4.9 Live Log Space, Remote Log Space, Remote Picker, dialog Server, Quick Connect và SSH import. Keyring giữ nguyên.
- [ ] 4.10 Settings, Log Format editor, columns, Command Palette, keymap người dùng và menu chuột phải.
- [ ] 4.11 Dialog mở file và thả file vào cửa sổ (thay `rfd` nếu nsh có sẵn).
- [ ] 4.12 Viết test bằng `nsh-testing` (fixture log trong `tests/fixtures`) cho các luồng: mở file, Filter, Search, Raw View, Focus Pane, dialog Server.
- [ ] 4.13 Làm bản nsh của `perf_probe` và `memory_budget_probe`. Xác nhận p99 ≤ 16,7 ms, không chậm hơn GPUI quá 10%, giới hạn `view-memory`, và memory trở về sau khi đóng tab.
- [ ] 4.14 Đi qua từng requirement trong `openspec/specs/` trên bản nsh. Ghi mọi khác biệt do control gốc vào design.md.
- [ ] 4.15 Đóng gói bản nsh thử nghiệm cho macOS và Windows bằng `nsh package`. Cập nhật workflow trong `.github/` (cài `nsh`, `nsh check`, `nsh test`).

## 5. Giai đoạn 4: gỡ GPUI

- [ ] 5.1 Chuyển bản phát hành chính sang nsh. Gắn tag cho bản GPUI cuối cùng.
- [ ] 5.2 Xoá `crates/log_gpui` và bỏ `gpui-pre`, `gpui-component`, `gpui-kit` khỏi workspace. Xác nhận `cargo tree` không còn chúng.
- [ ] 5.3 Xoá các test GPUI còn lại. Xác nhận không test nào import `gpui`.
- [ ] 5.4 Cập nhật CONTEXT.md, AGENTS.md, README/tài liệu build (CLI `nsh`, toolchain Rust, GTK 4.14+ và glibc 2.39 trên Linux).
