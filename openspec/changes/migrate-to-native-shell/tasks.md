## 1. Giai đoạn 0: spike nsh Rust (cổng go/no-go)

Đã merge. Kết quả: `spike-results/`. 1.5 chưa tick vì IME mới được mô phỏng.

- [x] 1.1 Cài CLI `nsh` ≥ 0.8.1 và dựng `spikes/nsh_grid_rust` bằng `nsh init --template rust`, ngoài workspace chính. Ghi lại cargo thường có đủ không.
- [x] 1.2 Đo baseline GPUI bằng `examples/perf_probe.rs --frames`, bản release, file 3.000.000 dòng.
- [x] 1.3 Lưới log bằng `virtual_list` Rust trên 3M dòng, có Syntax Color, một Highlight và Search. Đo Page Down, nhảy xa, kéo thanh cuộn.
- [x] 1.4 Histogram 2.000 cột bằng custom draw: hover và kéo chọn khoảng thời gian.
- [ ] 1.5 Phím tắt toàn cục, focus giữa ô nhập và lưới, IME tiếng Việt (mô phỏng).
- [x] 1.6 Indexing ở thread nền, tiến độ về UI qua signal. `russh` chạy cùng app.
- [x] 1.7 `nsh check`, `nsh test` và `nsh package` chạy được trên macOS.
- [ ] 1.8 Đo lưới log trong cửa sổ thật có paint, cùng một cách đo cho GPUI và nsh. Tìm nguyên nhân các khung 20–44 ms thỉnh thoảng xuất hiện. Kiểm độ chính xác pixel ở cuối list 3M dòng.
- [ ] 1.9 Kiểm tay IME tiếng Việt thật (Telex/VNI) trong ô Search, phím lặp của OS, kéo thanh cuộn thật.
- [ ] 1.10 Dựng thử trong Rust: cột co giãn bằng kéo chuột, cuộn ngang theo dòng dài nhất, chọn văn bản nhiều dòng và copy, menu chuột phải, menu bar, dialog mở file, thả file.
- [ ] 1.11 Quyết định `russh` + RSA: patch `quickjs-jit-stdlib` (script `bench/make-qjs-patch.sh`, phải chạy trước lệnh cargo đầu tiên, cả trên CI), bỏ RSA, hoặc tách SSH ra process riêng. Kiểm authentication, channel và sftp. Quyết định: patch, script `crates/log_nsh/bench/make-qjs-patch.sh` (`rsa =0.10.0-rc.18` của `russh =0.65.1` trong `log_core`; sửa thêm 7 chỗ trong code WebCrypto của QuickJS), nối vào `.github/workflows/nsh.yml`; đã build và `nsh check`/`nsh test` xanh trên macOS. Chưa kiểm: authentication, channel, sftp (còn mở), và CI thật.
- [ ] 1.12 Build và test trên CI macOS và Windows (và Linux best effort).
- [x] 1.13 Quyết định GO do người dùng chốt (không chờ 1.8–1.12): ADR `docs/adr/0018-ui-in-rust-on-native-shell-replaces-gpui.md`. Các mục chưa kiểm chứng (1.8–1.12) được theo dõi như rủi ro trong lúc làm giai đoạn 3 và 4.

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

- [x] 3.1 Lập bảng ánh xạ (ui-model-map.md): mỗi màn hình hoặc `Entity` GPUI trong `src/app` và `src/ui` sang view-model đích trong `log_core::ui_model`. Lập danh sách 76 file test dùng `VisualTestContext`/`TestAppContext` và test thay thế cho từng file.
- [ ] 3.2 View-model cửa sổ, sidebar, Project và tab (`tabs.rs`, `spaces.rs`, `projects.rs`, `persist.rs`). Chuyển test tương ứng.
  Trạng thái 3.2 (chưa tick): đã chuyển sang `ui_model::workspace` (session, sidebar, projects, rename, loading, new_space, status_bar) kèm test `log_core/tests/ui_model_workspace_*.rs`; 6 `OpenViewPort` đã thật trên `AppModel`. Còn: `tabs.rs`/`spaces.rs` (CRUD) và `State` chưa vào core (cần sửa `app/mod.rs` ở bước join J); 16 file test GPUI giữ nguyên tới J vì đi qua `create_log_space`.
- [ ] 3.3 View-model Parsed View và Raw View (`raw.rs`, `raw_list.rs`, `selection.rs`, `text_select.rs`, `marking.rs`). Chuyển test.
  Trạng thái (nhánh worktree-agent-a77a782626aeb9267, chưa tick): state và logic của Parsed/Raw View đã chuyển sang `log_core::ui_model::view` (`ViewState`, `RawViewModel`, `raw_list`, `text_select`, `selection`, `marking`, `selection_menu`, `cells`); `RawPort` thật trên `AppModel` trừ `reparse_edited_scratch_files` và `toggle_view_mode` (chờ 3.2 chuyển `queue_*`/`restore_active_session`). Test chuyển sang `crates/log_core/tests/ui_model_view_*.rs`; các test cần `AppModel` (TestApp) để lại cho bước J, nên chưa xoá hết test GPUI cũ.
- [ ] 3.4 View-model Filter, Search và Highlight (`filter.rs`, `search.rs`, `highlights.rs`, `go_to.rs`). Chuyển test.
  - Trạng thái: state/logic đã chuyển vào `ui_model::query`, `QueryPort` thật trên `AppModel` (trừ `apply_bar_color` cho selection/Marker). Test core: `ui_model_query_{filter,search,go_to,highlight}_test`. Chưa tick: còn test GPUI (Bottom View, Raw View, color bar/scratch editor, text_highlight, Live, persistence) chờ join.
- [ ] 3.5 Bỏ Time Histogram khỏi view-model: xoá `log_core::ui_model::histogram`, `HistogramPort` và test của nó, không chuyển `time_histogram_test`. Time Histogram đã bỏ khỏi thiết kế (2026-12-08, spec `log-filter`); trước đó task này là "View-model Time Histogram", phần Status dưới đây là tiến độ cũ.
  - Status: state and logic moved to `log_core::ui_model::histogram` (`HistogramModel`, `HistogramHost` + `refresh`), `HistogramPort for AppModel` real, GPUI layer reads the model. Core tests `crates/log_core/tests/ui_model_histogram_model.rs` (13, `--features testing`). Left: `time_histogram_test` stays until join J (its Filter/Bottom View/selected-row assertions need ports of 3.2/3.4/3.6), then delete; `time_histogram_test` custom-draw hit-test goes in the nsh flow (4.6).
- [ ] 3.6 View-model Bottom View, Floating Panel và context sidebar (`focus.rs`, `focus_window.rs`, `panels.rs`). Chuyển test. Trạng thái (nhánh 3.6): `focus::State`, panels, context sidebar, Focus Find + Recent Find, chiều cao/chọn text của pane, export text đã ở `log_core::ui_model::focus` (+ test `ui_model_focus_*`); `FocusPort` đã có impl thật trên `AppModel`, `AppView` chỉ còn keo GPUI. Còn lại cho bước J: test cần cả `AppModel` (find_filter_test, các test GPUI còn lại của 5 file) vì `AppModel` chưa ở core; `focus_window.rs`: chỉ phần nhận text của hai ô đã chuyển, cửa sổ OS và cờ "đang mở" chưa (cần thêm trường vào `State` ở J).
- [ ] 3.7 View-model Live, Remote, Remote Picker, dialog Server, Quick Connect, SSH import. Chuyển test.
  Tiến độ (3.7a, branch worktree-agent-afc535737f52b2e19): `LiveRuntime`, `GlobRuntime`, `CopyRead`/`FullReadRequest`, `TopAnchor` (số thuần) đã chuyển sang `log_core::ui_model::sources`; `SourcesPort` trên `AppModel` thật cho `active_space_is_live`, `is_dormant_tab`, `hold_info`, `toggle_follow`, `copies_root`, `archive_cache_root`, `copy_dirs_in_use`, `archive_dirs_in_use`, `delete_copy_of`. Test chuyển: `local_hold_menu_test`, phần tone của `live_controls_test` (-> `crates/log_core/tests/ui_model_sources_live_test.rs`). Chưa làm (3.7b và phần còn lại của 3.7a): remote, picker, server dialog, quick connect, SSH import, các lệnh `pump_live`/`toggle_pause`/`request_clear_*`, `top_row_anchor`; 16 file test còn dùng `AppView` (cần `TestModel for AppModel`, làm ở bước J).
- [ ] 3.8 View-model Settings, Log Format editor, columns, Command Palette, keymap. Chuyển test. Trạng thái (nhánh worktree-agent-ac455054df0c2ddc6, chưa xong): logic thuần ở `log_core::ui_model::settings` (columns, line_config, formats, format_editor, keymap, keyboard/KeyRouter, palette, settings), `SettingsPort` thật trên `AppModel`, lớp GPUI đọc từ đó; test thuần chuyển sang `crates/log_core/tests/ui_model_settings_{columns,keymap,formats}.rs`. Còn lại: `settings::State` chưa chuyển sang core (FormatEditor còn giữ `Entity<InputState>`), lệnh có `cx` trên `AppView` còn là đường chạy thật tới bước join, các test chéo nhóm (escape_dialogs, enter_steps_search, row_keys, tab_keys, read_again_in_place, phần Filter/Focus của columns_app, detected_field, log_name_column, log_format_app, text_zoom) chờ bước J.
- [ ] 3.9 Lớp GPUI chỉ còn đọc view-model và gọi lệnh. Xác nhận không còn test logic nào dùng `VisualTestContext`.
  Tiến độ bước J (nhánh worktree-agent-a12b0a2d2a93aa5d3, chưa xong, không đánh dấu 3.2–3.9): `AppModel` và mọi `State` con đã ở `log_core::ui_model::app` (J1, J2). Phần chỉ có ở GPUI nằm cạnh `AppView`: `raw_gpui` (scroll, editor, flash, list_bounds), `histogram_bounds`, `format_inputs`, `new_space_gui`, `rename_gui`, `remote_gui` (hộp thoại giữ `Entity<InputState>`; shell báo cho model qua `sources.shell_dialogs`). `tabs`, `loading`, `remote_cache` là `impl AppModel`; các stub của port (`refresh_after_space_change`, `rebuild_open_view_keeping_position`, `read_indexed_again_if_stale`, `reparse_edited_scratch_files`, `toggle_view_mode`, `top_row_anchor`/`restore_top_anchor`, `toggle_pause`, `request_clear_current_file`, `open_servers_dialog`, `apply_bar_color`, `drop_unused_remote_caches`, `release_servers_without_open_tabs`) đã có thân thật. `TestModel for AppModel` có; shell GPUI (`app/shell.rs`) chạy `Effect` và `ModelRt`; `app/ports.rs` đã xóa; `tabs.rs`/`loading.rs` của GPUI chỉ còn gọi vào model. Còn lại: (1) `restore_active_session` của model chạy `Effect::SyncLive` để shell chạy `sync_live_sources` (3.7b) — trong `TestApp` không có bước này nên test Dormant Tab (thả file của tab rời, `sources.live.sources`) còn ở `dormant_tab_test.rs`; (2) `top_row_anchor` đọc `view.top_row_hint` do shell báo (shell chưa ghi), `restore_top_anchor` ghi `view.top_row_restore` (shell chưa đọc) nên các đường `rebuild_open_view_*` của AppView vẫn dùng bản cũ trong `live.rs`; (3) ~330 test `#[gpui::test]` còn lại (xem báo cáo), mới chuyển `empty_canvas_test` và phần logic tab của `dormant_tab_test`/`tab_keys_test` sang `crates/log_core/tests/ui_model_workspace_{empty_canvas,tabs}.rs`; (4) 3.7b: `pump_live`, `sync_live_sources`, `set_live_window`, `request_clear_*`, remote*, server dialog, quick connect, SSH import, connection details, TextField cho `Entity<InputState>`; (5) `raw_list_test::a_drag_selects_text_to_paint_a_marker` hỏng sẵn từ trước (lệch với thay đổi Selection Menu), chưa sửa.

## 4. Giai đoạn 3: giao diện Rust trên nsh

- [x] 4.1 Tạo crate `crates/log_nsh` (app nsh template `rust`, `nsh.json`). Ghim phiên bản trong `Cargo.lock`/`nsh.lock`. Thêm `nsh check` vào CI. Áp dụng quyết định russh ở 1.11. Đã làm: crate có workspace riêng (loại khỏi workspace gốc bằng `exclude`, xem `crates/log_nsh/README.md`), `nsh-*` ghim `=0.8.1`, `Cargo.lock` riêng; cửa sổ tối thiểu (sidebar, tab bar giả, lưới Raw/Parsed qua Line Index và `virtual_list`); `nsh check` và `nsh test` (2 test đơn vị + 1 smoke test `nsh-testing`) xanh trên macOS. CI: `.github/workflows/nsh.yml` là bản nháp (macOS, Windows tách riêng), chưa chạy trên runner, `continue-on-error`. Windows chưa chạy.
- [ ] 4.2 Cầu nối view-model và signal: view-model chạy ở thread nền hoặc engine thread tuỳ việc, kết quả về UI qua channel đọc bởi task (signal chỉ dùng được ở engine thread). Mỗi tab giải phóng view-model ngay khi đóng.
- [ ] 4.3 Theme: ánh xạ theme dark hiện tại, màu Syntax Color và Highlight sang style của nsh.
- [ ] 4.4 Cửa sổ, thanh tiêu đề, sidebar, Project và tab. Đọc session của bản GPUI.
- [ ] 4.5 Parsed View và Raw View bằng `virtual_list`: cột, tô màu, chọn văn bản, cuộn ngang, Marker.
- [x] 4.6 ~~Time Histogram bằng custom draw.~~ Không làm: Time Histogram đã bỏ khỏi thiết kế (2026-12-08).
- [ ] 4.7 Filter, Search, Highlight, phrase chips và ô Go to Time cạnh Search (⌃G). Không dựng Go to Line: nó đã bỏ khỏi thiết kế (2026-12-08).
- [ ] 4.8 Bottom View, Floating Panel và context sidebar.
- [ ] 4.9 Live Log Space, Remote Log Space, Remote Picker, dialog Server, Quick Connect và SSH import. Keyring giữ nguyên.
- [ ] 4.10 Settings, Log Format editor, columns, Command Palette, keymap người dùng và menu chuột phải.
- [ ] 4.11 Dialog mở file và thả file vào cửa sổ (thay `rfd` nếu nsh có sẵn).
- [ ] 4.12 Viết test bằng `nsh-testing` (fixture log trong `tests/fixtures`) cho các luồng: mở file, Filter, Search, Raw View, Bottom View, dialog Server.
- [ ] 4.13 Làm bản nsh của `perf_probe` và `memory_budget_probe`. Xác nhận p99 ≤ 16,7 ms, không chậm hơn GPUI quá 10%, giới hạn `view-memory`, và memory trở về sau khi đóng tab.
- [ ] 4.14 Đi qua từng requirement trong `openspec/specs/` trên bản nsh. Ghi mọi khác biệt do control gốc vào design.md.
- [ ] 4.15 Đóng gói bản nsh thử nghiệm cho macOS và Windows bằng `nsh package`. Cập nhật workflow trong `.github/` (cài `nsh`, `nsh check`, `nsh test`).

## 5. Giai đoạn 4: gỡ GPUI

- [ ] 5.1 Chuyển bản phát hành chính sang nsh. Gắn tag cho bản GPUI cuối cùng.
- [ ] 5.2 Xoá `crates/log_gpui` và bỏ `gpui-pre`, `gpui-component`, `gpui-kit` khỏi workspace. Xác nhận `cargo tree` không còn chúng.
- [ ] 5.3 Xoá các test GPUI còn lại. Xác nhận không test nào import `gpui`.
- [ ] 5.4 Cập nhật CONTEXT.md, AGENTS.md, README/tài liệu build (CLI `nsh`, toolchain Rust, GTK 4.14+ và glibc 2.39 trên Linux).
