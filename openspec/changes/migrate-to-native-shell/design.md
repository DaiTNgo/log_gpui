## Context

- **Hiện trạng**: app là một crate `log_gpui` (khoảng 97k dòng Rust).
  - Khoảng 39k dòng trong 96 file gắn với GPUI: `src/app/` (65/67 file), `src/ui/` (19/21), `main.rs`, `theme.rs`, `keymap.rs`, cộng vài kiểu rò vào lõi.
  - Phần lõi gần như sạch GPUI: `remote/` (0/22 file), `workspace/` (0/10), `filter_index/`, search, highlight, palette. Nhưng còn một số chỗ rò:
    - `gpui::SharedString` trong `index/file.rs`, `parser/text.rs`, `live/cached.rs`, `extract.rs`, `model.rs`, `raw_view.rs`, `space_view.rs`, `view_data.rs`;
    - `Keystroke`/`Modifiers` trong `keymap.rs`;
    - `Pixels` và `IconName` trong `column.rs`;
    - `Rope` của `gpui-component` trong `raw_view.rs`;
    - `Hsla`/`Theme` trong `theme.rs`.
- **Các phần vẽ tay** (khó chuyển nhất):
  - lưới log `src/ui/canvas.rs` (1787 dòng: cột co giãn, tô màu từng đoạn, chọn vùng, chiều rộng theo dòng dài nhất);
  - Time Histogram (`src/app/time_histogram.rs`, `src/ui/time_histogram.rs`);
  - phrase chips, Floating Panel và Focus Pane.
- **Test**: 152 file. Khoảng 76 file dùng `VisualTestContext`/`TestAppContext` của GPUI. Phần còn lại chỉ đụng GPUI qua `SharedString`.
- **Native Shell v0.8.1, TSX** (theo tài liệu nsh.dev):
  - **Template và cấu trúc**: `nsh init <app> --template mixed` tạo một app TSX, cộng một crate nshm trong `ext/<name>-native/` mà `App.tsx` import được. Dependency nằm trong `nsh.json`, được ghim trong `nsh.lock`.
  - **Luồng chạy**: TSX chạy trên QuickJS trong engine thread, cùng reactive graph (signal kiểu Solid), layout Taffy và text layout. Main thread chỉ áp một commit mỗi lượt và lo cuộn.
  - **Hiệu năng**: tài liệu cảnh báo QuickJS là interpreter, chậm hơn nhiều so với native cho việc nặng.
  - **Đưa Rust sang TSX**:
    - Điểm vào là `#[native_module("…/native")] fn native(registry: &mut Registry)`, dùng `registry.register::<C>()`, `registry.module::<M>()`, `registry.class::<K>()`.
    - Hàm không `async` chạy ngay trong lời gọi TSX và trả giá trị. Hàm `async` trả Promise.
    - Kiểu được sinh từ chữ ký hàm vào `.nsh/types`: số, chuỗi, `Option`, `Vec`, `#[derive(JsObject)]`, `#[derive(PropEnum)]`, class, hàm TSX.
    - Trạng thái chia sẻ là `Signal<T>`/`Memo<T>`/`global::<T>()`. TSX nhận `Accessor<T>` một lượt JS sau, và ghi qua hàm của module.
    - Object của class sở hữu giá trị Rust, được giải phóng khi GC thu hồi hoặc khi gọi `dispose()`.
    - `#[component]` với `Prop<T>` và `Scope<E>`/`cx.emit` cho phép một view Rust (ví dụ dùng `virtual_list`) hiện trong TSX như `<Chart … onSelect={…}/>`.
  - **Chưa được tài liệu nói**: chi phí và cách copy dữ liệu mỗi lần TSX gọi sang Rust; `<List>` trong TSX lấy từng dòng từ Rust thì tốn bao nhiêu.
  - **List**: `<List each={…} estimatedItemSize={…}>` tạo ô gần viewport và tái sử dụng ô. Hàm dòng chạy một lần mỗi ô. Tài liệu đo khoảng 77 µs JS mỗi khung khi cuộn list 1000 dòng.
  - **Canvas** (`draw={(cx, {width, height}) => …}`, tập con Canvas 2D): bản vẽ được ghi một lần rồi phát lại native, và chỉ vẽ lại khi signal nó đọc đổi. Không có truy cập pixel. Trên GPUI, text trong Canvas chỉ gần đúng.
  - **Test**: `nsh test` với `import { open, test, expect } from "nsh/test"`, `app.type/press/waitFor`, các option `storage`, `clock`, `modules`… `--release` chạy cả `cargo test --release`. Kiểm kiểu bằng `nsh check`, lệnh này chạy `cargo check --all-targets` trước khi kiểm TS.
  - **Nhúng vào GPUI**: crate `nsh-platform-gpui` có `AppView` là một view GPUI, nạp bundle TSX qua `App::Js(Bundle::source(..))` với `AppOptions { inline_root: true, .. }`.
- **Baseline hiệu năng** đã có: `examples/perf_probe.rs`, `memory_budget_probe.rs`, `view_memory_probe.rs`; spec `view-memory` (50 B/dòng cho 1 file).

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
Spike là một app `nsh init spikes/nsh_grid --template mixed`, nằm ngoài workspace chính. Crate nshm `ext/nsh_grid-native` dùng `src/index` qua path dependency. Spike phải trả lời được:

1. **Lưới log, hai cách**, với file 3M dòng có nhiều đoạn màu (Syntax Color + Highlight + Search). Đo p99 khung hình khi kéo thanh cuộn và khi giữ Page Down, so với `perf_probe` của bản GPUI.
   - (a) `<List>` TSX. Mỗi ô gọi `grid.row(i)` của một `#[class]` Rust, nhận về text và các span màu (`#[derive(JsObject)]`). Đo thêm thời gian một lời gọi TSX sang Rust.
   - (b) `#[component] LogGrid` Rust dùng `virtual_list`, hiện trong TSX là `<LogGrid space={…} onSelect={…}/>`. TSX chỉ truyền props và nghe event.
2. **Cột co giãn và chiều rộng ngang**: kéo đổi độ rộng cột, cuộn ngang theo dòng dài nhất.
3. **Histogram**: vẽ 2.000 cột bằng `Canvas` TSX (dữ liệu bin lấy một lần từ Rust), có hover và kéo chọn khoảng thời gian. So với một `#[component]` Rust nếu chậm.
4. **Bàn phím**: phím tắt toàn cục từ TSX, focus giữa ô nhập và lưới, IME tiếng Việt trong ô Search.
5. **Async và trạng thái**:
   - Indexing chạy trong Rust, tiến độ đẩy sang TSX qua `Signal`/`global::<T>()`.
   - Một hàm `async` Rust trả Promise.
   - Một kết nối `russh` (tokio) chạy cùng engine thread.
6. **Nhúng vào GPUI**: nạp bundle TSX vào cửa sổ GPUI Kit hiện tại qua `nsh-platform-gpui` `AppView` (xem D4). Kiểm tra phiên bản GPUI có khớp `gpui-pre` không.
7. **Build**: `nsh check`, `nsh test --release`, `nsh package` trên CI macOS và Windows. Ghi lại có cần fork cargo không.

**Cổng**: GO khi đạt cả ba điều sau:
- (1) ít nhất một trong hai cách (a)/(b) có p99 ≤ 16,7 ms và không chậm hơn GPUI quá 10%;
- (4) phím tắt và IME chạy được;
- (7) build và test được trên CI macOS và Windows.

Không đạt thì dừng change và ghi kết quả vào một ADR.

*Thay thế đã cân nhắc*: chuyển thẳng từng màn hình mà không spike. Bị loại vì chưa biết lưới log có chạy đủ nhanh khi UI là TSX trên QuickJS không.

### D2. Ranh giới TSX / Rust
Quy tắc: **TSX dựng và sắp xếp view. Rust giữ dữ liệu và làm mọi việc theo dòng.**

| Ở TSX | Ở Rust (`log_core` + `ext/log-native`) |
|---|---|
| Cửa sổ, sidebar, tab, Project switcher | Line Index, parser, Log Format |
| Thanh Filter, Search, Highlight, phrase chips (phần nhập liệu) | Filter, Search, Highlight: tính kết quả, số đếm, màu |
| Dialog Server, Remote Picker, Quick Connect, Settings, Log Format editor | Remote, SSH, keyring, live tail |
| Command Palette, menu, keymap binding | Danh sách lệnh và `Shortcut` (lõi) |
| Focus Pane và Floating Panel (bố cục) | Ngữ cảnh dòng của Focus Pane |
| Lưới log và histogram nếu spike chọn TSX | Lưới log và histogram nếu spike chọn `#[component]` |
| Trạng thái thuần trình bày (panel nào mở, hover) | Trạng thái màn hình có ý nghĩa (view-model, D4) |

- TSX không bao giờ nhận danh sách mọi dòng. Nó chỉ nhận các dòng đang hiện, số đếm và kết quả đã tính.
- Mỗi lời gọi sang Rust trong đường nóng (cuộn, gõ Search) phải là một lời gọi theo lô, không phải một lời gọi cho mỗi đoạn màu.

*Lý do*: QuickJS chậm với việc nặng. Line Index và Filter đã được tối ưu trong Rust. Ranh giới này cũng giữ được test hiện có.

*Thay thế*: viết logic màn hình bằng TS với signal. Bị loại vì phải viết lại và test lại logic đã có, và đặt việc nặng lên QuickJS.

### D3. Workspace Cargo với crate `log_core`
Chuyển repo thành workspace gồm các crate:
- `crates/log_core`: lõi và view-model, không UI;
- `crates/log_gpui`: app hiện tại, giữ tới giai đoạn 4;
- `ext/log-native`: crate nshm.

App nsh (thư mục chứa `nsh.json`, `App.tsx`, `src/**/*.tsx`) nằm ở `ui/`.

Kiểu GPUI trong lõi được thay như sau:

| Hiện tại | Thay bằng |
|---|---|
| `gpui::SharedString` | `Arc<str>` (hoặc newtype `Text` rẻ khi clone) |
| `gpui::Keystroke`, `Modifiers` | `Shortcut` của app (đã có), cộng hàm chuyển đổi ở từng crate UI |
| `gpui::Pixels` trong `column.rs` | `f32` (đơn vị logic) |
| `gpui_kit::assets::IconName` | enum `Icon` của lõi (`#[derive(PropEnum)]` ở `ext/log-native`) |
| `gpui_component::input::Rope` | `ropey::Rope` hoặc `&str`; phần cần Rope chuyển sang crate UI |
| `Hsla`, `Theme` | màu `Rgba` của lõi; theme chuyển sang TSX (Tailwind class/token) |

*Lý do*: giai đoạn 1 phát hành được mà người dùng không thấy khác gì. Nó cũng giảm đáng kể phần phải viết lại.

### D4. View-model Rust, đưa sang TSX qua `#[class]`
Trạng thái và lệnh của màn hình hiện nằm trong `Entity<T>` và `Context<T>` của GPUI. Chúng được chuyển thành struct Rust thuần trong `log_core::ui_model`, không phụ thuộc nsh. Mỗi view-model có:
- trạng thái;
- các hàm lệnh (`apply_filter`, `scroll_to`, `toggle_marker`…);
- các sự kiện ra ngoài.

`ext/log-native` bọc từng view-model thành `#[class]`:
- Trạng thái đưa ra dưới dạng `Signal`/`Memo` (TSX đọc bằng `Accessor`).
- Lệnh là method.
- Việc nặng là `async fn`, trả Promise.
- Kiểu trao đổi là `#[derive(JsObject)]`/`#[derive(PropEnum)]`. Kiểu TS được sinh vào `.nsh/types`.
- Mỗi Log Space hoặc tab là một object class, gọi `dispose()` khi đóng tab để trả memory ngay, không chờ GC.

*Lý do*: test dựa vào `VisualTestContext` chuyển được sang `cargo test` trên view-model thuần. Lớp GPUI và lớp TSX dùng chung một logic trong lúc chuyển.

### D5. Chuyển dần bằng nhúng vào GPUI, có phương án hai binary
- Nếu spike cho thấy `nsh-platform-gpui` chạy được với GPUI của app, mỗi màn hình được viết lại bằng TSX rồi nạp vào chỗ của nó trong app GPUI hiện tại qua `AppView` (`inline_root: true`).
- Nếu không, app nsh trong `ui/` là binary thứ hai, chạy song song với `log_gpui` trên cùng thư mục dữ liệu. Nó được hoàn thiện theo thứ tự màn hình ở tasks, và chỉ thay `log_gpui` khi đủ tính năng.

Trong cả hai trường hợp, định dạng session và settings không đổi.

### D6. Lưới log: chọn sau spike
- Ưu tiên cách (b), `#[component] LogGrid` Rust. Đường cuộn không qua QuickJS, và có thể dùng lại logic tô màu và đo chiều rộng hiện có.
- Chỉ chọn (a), `<List>` TSX, nếu số đo ngang (b) và lời gọi theo lô sang Rust rẻ, vì khi đó toàn bộ giao diện ở một ngôn ngữ.
- Time Histogram áp dụng cùng quy tắc với `Canvas` TSX và `#[component]`.

### D7. Test và kiểm kiểu
- **Logic**: test view-model Rust (`cargo test`) thay cho test `VisualTestContext`. Mỗi test cũ được ánh xạ sang một test mới, ghi trong tasks.
- **Luồng giao diện**: `nsh test` với `open("./App.tsx", { storage, clock, … })`, cho các luồng chính: mở file, Filter, Search, Raw View, Focus Pane, dialog Server. File log mẫu nằm trong `tests/fixtures`.
- **Kiểm kiểu**: `nsh check` phải sạch trên CI, kể cả kiểu sinh từ `ext/log-native`.
- **Hiệu năng**: bản nsh của `perf_probe` và `memory_budget_probe` để so sánh hai bên. Có thể dùng `nsh test --trace` để xem khung hình.

## Risks / Trade-offs

- [UI trên QuickJS làm cuộn hoặc gõ Search chậm] → Ranh giới D2 giữ việc nặng trong Rust. Lưới log ưu tiên `#[component]` Rust (D6). Spike đo cả hai cách.
- [Chi phí lời gọi TSX sang Rust chưa được tài liệu nói] → Spike đo. Đường nóng chỉ dùng lời gọi theo lô.
- [nsh v0.8 còn đổi API hoặc có lỗi] → Ghim phiên bản `nsh` và crate nshm trong `nsh.lock`/`Cargo.lock`. Lõi và view-model không phụ thuộc nsh nên rủi ro được khoanh vùng trong `ext/log-native` và `ui/`.
- [Thêm một ngôn ngữ (TS) và một bộ công cụ (CLI `nsh`) vào repo] → Chấp nhận, vì đó là mục đích của yêu cầu. Không cần Node.js. `nsh check` và `nsh test` chạy được trên CI.
- [Object class bị GC thu hồi muộn, giữ memory của file đã đóng] → Gọi `dispose()` khi đóng tab hoặc rời Log Space, và kiểm bằng `memory_budget_probe`.
- [Mô hình focus và bàn phím của control gốc khác GPUI (ô nhập giữ phím, Tab, IME)] → Spike thử phím tắt toàn cục và IME. Keymap đi qua `Shortcut` của lõi.
- [Hai lớp giao diện song song làm tăng công giữ trong lúc chuyển] → Logic nằm ở view-model dùng chung. Giới hạn thời gian song song bằng thứ tự màn hình cố định.
- [Linux: GTK 4.14+ và glibc 2.39 là yêu cầu mới; CI Linux hiện chỉ "best effort"] → Ghi rõ yêu cầu hệ thống. Giữ Linux là best effort như hiện nay.
- [Binary nsh chưa được ký] → Cài qua Homebrew hoặc build từ nguồn trên CI. Ghi vào tài liệu build.

## Migration Plan

1. Giai đoạn 0, spike, rồi quyết định GO hoặc NO-GO. Chọn D5 và D6. Ghi kết quả vào ADR.
2. Giai đoạn 1: tách workspace và `log_core`, bỏ kiểu GPUI khỏi lõi. Phát hành bản GPUI như thường.
3. Giai đoạn 2: tách view-model Rust từng màn hình và chuyển test sang view-model. Phát hành bản GPUI như thường.
4. Giai đoạn 3: dựng `ext/log-native` và giao diện TSX trong `ui/` theo thứ tự màn hình (theo D5). Bản nsh được phát hành dạng thử nghiệm.
5. Giai đoạn 4: khi bản nsh đủ mọi requirement, chuyển bản phát hành chính sang nsh, rồi gỡ `log_gpui` và các dependency GPUI.

**Rollback**:
- Giai đoạn 1 và 2 không đổi hành vi, nên rollback chỉ là revert.
- Ở giai đoạn 3, bản GPUI vẫn là bản chính.
- Ở giai đoạn 4, giữ tag của bản GPUI cuối cùng. Session và settings giữ cùng định dạng nên người dùng quay lại được.

## Open Questions

- Một lời gọi TSX sang Rust tốn bao nhiêu? `Vec`/`JsObject` có bị copy qua JSON hay chuyển thẳng?
- `nsh-platform-gpui` có chạy được với `gpui-pre` mà app đang dùng không, hay cần cùng phiên bản GPUI?
- Có bắt buộc bản fork `huacnlee/cargo` không, hay cargo thường đủ cho crate nshm?
- Phiên bản crate nshm nào khớp với `nsh` 0.8.1? Tài liệu Rust ghi `nsh-engine = "0.1"`, `nsh-testing = "0.1"`.
- nsh có dialog chọn file và thả file vào cửa sổ để thay `rfd` không?
- Tokio runtime của `russh` nên chạy riêng hay dùng runtime của nsh?
- Chọn văn bản nhiều dòng trong list có tái sử dụng ô làm được không, hay phải tự làm trong `LogGrid`?
- Theme hiện tại (dark mặc định, màu Syntax Color và Highlight) ánh xạ sang Tailwind class/token của nsh thế nào?
