## 1. Giai đoạn 0: spike nsh TSX (cổng go/no-go)

- [ ] 1.1 Cài CLI `nsh` ≥ 0.8.1. Tạo `spikes/nsh_grid` bằng `nsh init --template mixed`, nằm ngoài workspace chính. Ghi lại có cần fork `huacnlee/cargo` không, và phiên bản crate nshm nào khớp.
- [ ] 1.2 Đo baseline của bản GPUI bằng `examples/perf_probe.rs`, bản release, file 3.000.000 dòng: p99 khung hình khi kéo thanh cuộn và khi giữ Page Down, có Syntax Color, một Highlight Rule và một Search.
- [ ] 1.3 Trong `ext/nsh_grid-native`, đưa một `#[class] Grid` (dùng `src/index` qua path dependency) sang TSX. Đo thời gian một lời gọi TSX sang Rust, và một lời gọi theo lô 60 dòng có span màu (`#[derive(JsObject)]`).
- [ ] 1.4 Lưới cách (a): `<List>` TSX, mỗi ô lấy dòng từ `Grid`. Đo như 1.2.
- [ ] 1.5 Lưới cách (b): `#[component] LogGrid` Rust dùng `virtual_list`, hiện trong TSX với props và event. Đo như 1.2.
- [ ] 1.6 Thử cột co giãn bằng kéo chuột và cuộn ngang theo dòng dài nhất, trên cách nhanh hơn.
- [ ] 1.7 Thử Time Histogram 2.000 cột bằng `Canvas` TSX: hover và kéo chọn khoảng thời gian. Nếu chậm thì thử bằng `#[component]`.
- [ ] 1.8 Thử phím tắt toàn cục từ TSX, chuyển focus giữa ô nhập và lưới, và gõ tiếng Việt (IME) trong ô Search.
- [ ] 1.9 Thử Indexing trong Rust, tiến độ đẩy sang TSX qua `Signal`/`global::<T>()`. Thử một `async fn` trả Promise, và một kết nối `russh` (tokio) chạy cùng app.
- [ ] 1.10 Thử nhúng bundle TSX vào cửa sổ GPUI Kit của app hiện tại qua `nsh-platform-gpui` `AppView`.
- [ ] 1.11 Chạy `nsh check`, `nsh test --release` và `nsh package` cho spike trên CI macOS và Windows.
- [ ] 1.12 Ghi kết quả và quyết định GO/NO-GO vào `docs/adr/` theo cổng ở design.md D1. Chọn cách vẽ lưới và histogram (D6) và cách chuyển (D5). NO-GO thì dừng change tại đây.

## 2. Giai đoạn 1: workspace và `log_core`

- [x] 2.1 Chuyển repo thành workspace Cargo: `crates/log_core`, `crates/log_gpui`. Giữ `cargo build`/`cargo test` và CI chạy như cũ.
- [x] 2.2 Thay `gpui::SharedString` bằng `Arc<str>` (hoặc newtype `Text`) trong `index/file.rs`, `parser/text.rs`, `live/cached.rs`, `extract.rs`, `model.rs`, `raw_view.rs`, `space_view.rs`, `view_data.rs`. Chuyển đổi ở biên `log_gpui`.
- [x] 2.3 Bỏ `gpui::Keystroke`/`Modifiers` khỏi `keymap.rs`: giữ `Shortcut` trong lõi, chuyển `from_keystroke`/`keystroke` sang `log_gpui`.
- [x] 2.4 Bỏ `Pixels` và `IconName` khỏi `column.rs` (dùng `f32` và enum `Icon` của lõi). Bỏ `Rope` của `gpui-component` khỏi `raw_view.rs`. Chuyển `theme.rs` sang `log_gpui`.
- [x] 2.5 Chuyển các module không UI sang `log_core`: index, parser, filter_index, filter, search*, highlight, palette, column(s), remote, live, workspace, archive*, các model.
- [x] 2.6 Thêm kiểm tra CI: `cargo tree -p log_core` không chứa `gpui`/`nsh`.
- [ ] 2.7 Chạy test của các module đã chuyển. Mở app GPUI, mở một Log Space, lọc, tìm và xem Raw View để xác nhận không đổi hành vi.
  - Phần tự động đã chạy xong (`cargo test -p log_core` và 45 binary test của `log_gpui` liên quan tới module đã chuyển, đều xanh). **Chưa làm phần thủ công**: mở app GPUI, mở một Log Space, lọc, tìm và xem Raw View, cần người thực hiện.

## 3. Giai đoạn 2: view-model Rust không UI

- [ ] 3.1 Lập bảng ánh xạ: mỗi màn hình hoặc `Entity` GPUI trong `src/app` và `src/ui` sang view-model đích trong `log_core::ui_model`, và phần nào sẽ là TSX theo bảng ranh giới ở design.md D2. Lập danh sách 76 file test dùng `VisualTestContext`/`TestAppContext` và test thay thế cho từng file.
- [ ] 3.2 View-model cửa sổ, sidebar, Project và tab (`tabs.rs`, `spaces.rs`, `projects.rs`, `persist.rs`). Chuyển test tương ứng.
- [ ] 3.3 View-model Parsed View và Raw View (`raw.rs`, `raw_list.rs`, `selection.rs`, `text_select.rs`, `marking.rs`). Chuyển test.
- [ ] 3.4 View-model Filter, Search và Highlight (`filter.rs`, `search.rs`, `highlights.rs`, `go_to.rs`). Chuyển test.
- [ ] 3.5 View-model Time Histogram. Chuyển test.
- [ ] 3.6 View-model Focus Pane, Floating Panel và context sidebar (`focus.rs`, `focus_window.rs`, `panels.rs`). Chuyển test.
- [ ] 3.7 View-model Live, Remote, Remote Picker, dialog Server, Quick Connect, SSH import (`live.rs`, `remote*.rs`, `server_dialog.rs`, `quick_connect.rs`, `ssh_import.rs`). Chuyển test.
- [ ] 3.8 View-model Settings, Log Format editor, columns, Command Palette, keymap (`view_settings.rs`, `format_editor.rs`, `columns.rs`, `commands.rs`, `keyboard.rs`). Chuyển test.
- [ ] 3.9 Lớp GPUI chỉ còn đọc view-model và gọi lệnh. Xác nhận không còn test logic nào dùng `VisualTestContext`.

## 4. Giai đoạn 3: crate nshm và giao diện TSX

- [ ] 4.1 Tạo app nsh trong `ui/` (`nsh.json`, `App.tsx`) và crate nshm `ext/log-native` với `#[native_module("log/native")]`. Ghim phiên bản trong `nsh.lock`/`Cargo.lock`. Thêm `nsh check` vào CI.
- [ ] 4.2 Trong `ext/log-native`, bọc view-model thành `#[class]`: trạng thái là `Signal`/`Memo`, việc nặng là `async fn`, kiểu là `JsObject`/`PropEnum`, có `dispose()` khi đóng tab. Kiểm kiểu sinh trong `.nsh/types`.
- [ ] 4.3 Theme: ánh xạ theme dark hiện tại, màu Syntax Color và Highlight sang token hoặc class của nsh.
- [ ] 4.4 TSX: cửa sổ, thanh tiêu đề, sidebar, Project và tab. Đọc session của bản GPUI.
- [ ] 4.5 Parsed View và Raw View theo cách đã chọn ở 1.12 (`#[component] LogGrid` hoặc `<List>` TSX): cột, tô màu, chọn văn bản, cuộn ngang, Marker.
- [ ] 4.6 Time Histogram theo cách đã chọn ở 1.12.
- [ ] 4.7 TSX: Filter, Search, Highlight, phrase chips và Go To.
- [ ] 4.8 TSX: Focus Pane, Floating Panel và context sidebar.
- [ ] 4.9 TSX: Live Log Space, Remote Log Space, Remote Picker, dialog Server, Quick Connect và SSH import. Keyring vẫn ở Rust.
- [ ] 4.10 TSX: Settings, Log Format editor, columns, Command Palette, keymap người dùng và menu chuột phải.
- [ ] 4.11 Dialog mở file và thả file vào cửa sổ (thay `rfd` nếu nsh có sẵn).
- [ ] 4.12 Viết test bằng `nsh test` (`open("./App.tsx")`, fixture log trong `tests/fixtures`) cho các luồng: mở file, Filter, Search, Raw View, Focus Pane, dialog Server.
- [ ] 4.13 Làm bản nsh của `perf_probe` và `memory_budget_probe`. Xác nhận p99 ≤ 16,7 ms, không chậm hơn GPUI quá 10%, giới hạn `view-memory`, và memory trở về sau khi đóng tab.
- [ ] 4.14 Đi qua từng requirement trong `openspec/specs/` trên bản nsh. Ghi mọi khác biệt do control gốc vào design.md.
- [ ] 4.15 Đóng gói bản nsh thử nghiệm cho macOS và Windows bằng `nsh package`. Cập nhật workflow trong `.github/` (cài `nsh`, `nsh check`, `nsh test --release`).

## 5. Giai đoạn 4: gỡ GPUI

- [ ] 5.1 Chuyển bản phát hành chính sang nsh. Gắn tag cho bản GPUI cuối cùng.
- [ ] 5.2 Xoá `crates/log_gpui` và bỏ `gpui-pre`, `gpui-component`, `gpui-kit` khỏi workspace. Xác nhận `cargo tree` không còn chúng.
- [ ] 5.3 Xoá các test GPUI còn lại. Xác nhận không test nào import `gpui`.
- [ ] 5.4 Cập nhật CONTEXT.md, AGENTS.md, README/tài liệu build (CLI `nsh`, toolchain Rust, yêu cầu GTK 4.14+ và glibc 2.39 trên Linux). Viết ADR "Giao diện viết bằng TSX trên Native Shell thay cho GPUI".
