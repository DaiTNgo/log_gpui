## Context

- **Hiện trạng**: app là một crate `log_gpui` (khoảng 97k dòng Rust). Khoảng 39k dòng trong 96 file gắn với GPUI: `src/app/` (65/67 file), `src/ui/` (19/21), `main.rs`, `theme.rs`, `keymap.rs`. Lõi gần như sạch GPUI; các chỗ rò (`SharedString`, `Keystroke`, `Pixels`, `IconName`, `Rope`, `Hsla`/`Theme`) đã được tách ở giai đoạn 1.
- **Các phần vẽ tay** (khó chuyển nhất): lưới log `src/ui/canvas.rs` (1787 dòng: cột co giãn, tô màu từng đoạn, chọn vùng, chiều rộng theo dòng dài nhất), Time Histogram, phrase chips, Floating Panel, Bottom View.
- **Test**: 152 file, khoảng 76 file dùng `VisualTestContext`/`TestAppContext`.
- **Native Shell 0.8.1, template `rust`** (nsh.dev: "A whole app can be Rust too: the same elements and signals, compiled to native code"): `#[component]`, `view()`, `text()`, `signal`, `virtual_list`, custom draw. Dựng view gốc của từng nền tảng; text input, selection, IME và accessibility là của hệ điều hành. Signal chỉ dùng được ở engine thread. Crate `nsh-*` đều 0.8.1.
- **Kết quả spike** (`spike-results/`):
  - *TSX/`mixed`*: một lời gọi TSX→Rust 0,04–0,14 µs; lô 60 dòng có span 0,85–1,2 ms (hầu hết là tạo object QuickJS). `<List>` TSX: Page Down cộng dồn khoảng 37 ms (p99 46 ms), NO-GO. Hướng này bị bỏ.
  - *Rust thuần*: lưới `virtual_list` 3M dòng, headless p99 Page Down 1,35 ms, nhảy xa 3,5 ms (4,4 ms với search). Cửa sổ thật: 27/32 lượt đo có p99 ≤ khoảng 16,9 ms; 5 lượt vượt (19–25 ms) do 1–3 khung 20–44 ms chưa rõ nguyên nhân. Màn hình đổi 120/60 Hz giữa các lượt nên p99 bị lượng tử hoá (8,33/16,67 ms).
  - *Baseline GPUI* (headless, `TestAppContext`): kéo thanh cuộn p50 7,5–7,9 ms, p99 25–62 ms; Page Down p50 2,5 ms, p99 13–45 ms; 27–37 B/dòng. Không có baseline cửa sổ thật.
  - Chưa kiểm chứng: IME thật, Windows/Linux, cột co giãn, cuộn ngang, chọn văn bản nhiều dòng, menu, dialog, thả file, `russh` auth/channel/sftp, theme.

## Goals / Non-Goals

**Goals:**
- Quyết định go/no-go dựa trên số đo, trước khi viết lại bất kỳ màn hình nào.
- Giao diện viết bằng TSX. Logic nặng và mọi thứ chạm vào dòng log ở trong Rust.
- Mỗi giai đoạn để lại một app chạy được và phát hành được.
- Lõi tách khỏi framework UI.
- Giữ hành vi của mọi spec hiện có, cùng hiệu năng cuộn và memory.

**Non-Goals:**
- Nền tảng mới (iOS, Android, Web, TUI).
- Chuyển lõi hay view-model sang TS.
- Thiết kế lại giao diện. Chỉ chấp nhận khác biệt do control gốc của nền tảng.
- Đổi Line Index, remote hay live tail.

## Decisions

### D1. Spike trước, có cổng go/no-go
Spike (`spikes/nsh_grid_rust`, template `rust`) nằm ngoài workspace chính và dùng `src/index`. Nó trả lời:

1. Lưới log `virtual_list` trên file 3M dòng có nhiều đoạn màu: p99 khung hình khi kéo thanh cuộn và giữ Page Down, đo trong cửa sổ thật.
2. Cột co giãn, cuộn ngang theo dòng dài nhất, chọn văn bản nhiều dòng.
3. Histogram 2.000 cột bằng custom draw, có hover và kéo chọn.
4. Phím tắt toàn cục, focus ô nhập/lưới, IME tiếng Việt thật.
5. Indexing ở thread nền, tiến độ qua signal, `russh` cùng app.
6. `nsh check`, `nsh test`, `nsh package` trên CI macOS và Windows.

**Cổng**: GO khi đạt cả ba điều sau:
- (1) p99 ≤ 16,7 ms và không chậm hơn GPUI quá 10% (cùng cách đo, cùng máy);
- (4) phím tắt và IME chạy được;
- (6) build và test được trên CI macOS và Windows.

Không đạt thì dừng change và ghi vào một ADR.

### D2. Ranh giới view và view-model
Quy tắc: **view (`log_nsh`) chỉ dựng và sắp xếp. View-model và mọi việc theo dòng nằm trong `log_core`.** Việc nặng (đọc dòng, parse, Filter, Search, Highlight, đếm) chạy ở thread nền; engine thread chỉ nhận kết quả đã tính. View không giữ bản sao mọi dòng, chỉ các dòng đang hiện.

*Lý do*: engine thread phải giữ khung hình; test hiện có chuyển được sang view-model bằng `cargo test`.

### D3. Workspace Cargo với crate `log_core` (đã làm ở giai đoạn 1)
- `crates/log_core`: lõi và view-model, không UI;
- `crates/log_gpui`: app hiện tại, giữ tới giai đoạn 4;
- `crates/log_nsh`: app nsh template `rust`.

Kiểu GPUI trong lõi đã được thay: `SharedString` → `Text` (`SmolStr`, cùng biểu diễn nên memory không đổi); `Keystroke`/`Modifiers` → `Shortcut` của lõi cùng trait chuyển đổi ở từng crate UI; `Pixels` → `f32`; `IconName` → enum `Icon` của lõi; `Rope` → chuyển sang crate UI; `Theme` → `log_gpui::theme`, bản nsh có theme riêng.

### D4. View-model Rust thuần
Trạng thái và lệnh của màn hình chuyển từ `Entity<T>`/`Context<T>` thành struct Rust thuần trong `log_core::ui_model`, không phụ thuộc framework UI: trạng thái, các hàm lệnh (`apply_filter`, `scroll_to`, `toggle_marker`…) và sự kiện ra ngoài. Hai lớp UI (GPUI và nsh) cùng đọc nó trong lúc chuyển. Cầu nối sang nsh: kết quả từ thread nền về UI qua channel mà một task đọc rồi ghi signal (signal chỉ dùng ở engine thread). Mỗi tab giữ view-model riêng và drop nó khi đóng.

### D5. Chuyển dần bằng hai binary song song
Không nhúng vào GPUI: `gpui-pre` 0.3.11 (qua gpui-kit 0.9.0) không khớp `gpui-fast` của nsh. `log_nsh` là binary thứ hai, chạy song song với `log_gpui` trên cùng thư mục dữ liệu, hoàn thiện theo thứ tự màn hình trong tasks và thay `log_gpui` khi đủ tính năng. Định dạng session và settings không đổi.

### D6. Lưới log
Lưới log là `virtual_list` Rust, tô màu và đo chiều rộng bằng logic hiện có trong lõi. Phần này cần kiểm trong cửa sổ thật (task 1.8–1.10). Time Histogram đã bỏ khỏi thiết kế (2026-12-08) nên bản nsh không dựng nó; phép đo histogram custom draw trong spike chỉ còn là kết quả đã ghi.

### D7. Test và kiểm kiểu
- **Logic**: test view-model Rust (`cargo test`) thay cho test `VisualTestContext`; mỗi test cũ ánh xạ sang một test mới (task 3.1).
- **Luồng giao diện**: `nsh-testing` cho mở file, Filter, Search, Raw View, Bottom View, dialog Server, với fixture trong `tests/fixtures`. Harness headless không định tuyến `on_key_down` thô trên idiom macOS (chỉ trên Linux), nên phím phải được kiểm thêm trong cửa sổ thật.
- **Kiểm kiểu**: `nsh check` sạch trên CI.
- **Hiệu năng**: bản nsh của `perf_probe` và `memory_budget_probe`, đo cùng cách với GPUI.

## Risks / Trade-offs

- [Khung 20–44 ms thỉnh thoảng trong cửa sổ thật; chi phí commit đầu sau idle ~10–15 ms] → task 1.8 tìm nguyên nhân trước khi chốt GO; đo cả hai bên cùng cách.
- [nsh v0.8 còn đổi API hoặc có lỗi] → ghim `nsh-*` 0.8.1 trong `Cargo.lock`/`nsh.lock`; lõi và view-model không phụ thuộc nsh nên rủi ro nằm trong `log_nsh`.
- [`russh` + RSA xung đột với `quickjs-jit-stdlib` do CLI `nsh` luôn kéo `nsh-engine`] → chọn một trong: patch qua `[patch.crates-io]` (script chạy trước cargo, cả CI), bỏ RSA (mất khoá RSA), hoặc tách SSH ra process riêng (task 1.11).
- [Widget chưa thử: cột co giãn, cuộn ngang, chọn văn bản nhiều dòng, menu, dialog, thả file] → task 1.10; nếu thiếu nhiều có thể phải tự viết trong `log_nsh`.
- [Mất hot-reload của TSX] → chấp nhận; ghi vào ADR.
- [Hai lớp UI song song tăng công giữ trong lúc chuyển] → logic nằm ở view-model dùng chung; thứ tự màn hình cố định.
- [Độ chính xác pixel ở cuối list 3M dòng (offset `f32`, bước 4 pt ở 54M pt)] → task 1.8.
- [Linux: GTK 4.14+ và glibc 2.39] → ghi rõ, Linux best effort.
- [Binary nsh chưa được ký] → Homebrew hoặc build từ nguồn trên CI; ghi vào tài liệu build.

## Migration Plan

1. Giai đoạn 0: spike, hoàn tất các task chưa kiểm, quyết định GO/NO-GO, viết ADR.
2. Giai đoạn 1: workspace và `log_core` (đã làm trên branch riêng, chờ merge). Phát hành bản GPUI như thường.
3. Giai đoạn 2: view-model từng màn hình; chuyển test. Phát hành bản GPUI như thường.
4. Giai đoạn 3: `log_nsh` theo thứ tự màn hình; phát hành bản nsh thử nghiệm.
5. Giai đoạn 4: khi bản nsh đủ mọi requirement, chuyển bản chính sang nsh, gỡ `log_gpui` và dependency GPUI.

**Rollback**: giai đoạn 1–2 không đổi hành vi nên chỉ cần revert. Giai đoạn 3 bản GPUI vẫn là bản chính. Giai đoạn 4 giữ tag bản GPUI cuối; session và settings cùng định dạng.

## Open Questions

- Nguyên nhân các khung 20–44 ms và chi phí commit đầu sau idle.
- IME tiếng Việt thật (Telex/VNI) có hoạt động trong ô nhập gốc của nsh không.
- Chọn văn bản nhiều dòng trong `virtual_list` có sẵn hay phải tự làm?
- nsh Rust có menu bar, context menu, dialog mở file, thả file không (`pick_paths` và `onFileDrop` thấy ở spike TSX, chưa thử ở Rust)?
- Chọn phương án nào cho `russh` + RSA?
- Theme hiện tại ánh xạ sang style nsh thế nào?
