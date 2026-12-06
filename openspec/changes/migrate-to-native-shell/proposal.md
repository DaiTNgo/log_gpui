## Why

Giao diện của app hiện viết trên GPUI (`gpui-pre`) cùng `gpui-component` và `gpui-kit`. GPUI tự vẽ mọi thứ bằng GPU. Vì vậy app không có control gốc của hệ điều hành (menu, ô nhập, cuộn, accessibility), và mỗi chi tiết giao diện đều phải tự làm và tự giữ bằng Rust. Viết UI bằng Rust cũng chậm: mỗi lần sửa giao diện phải build lại cả app.

Native Shell (nsh, https://nsh.dev) là framework UI của cùng nhóm làm `gpui-component`. Nó dựng view gốc của từng nền tảng: AppKit/CoreText trên macOS, GTK 4/Pango trên Linux, Win32/DirectWrite trên Windows. Giao diện viết bằng **TSX** chạy trên QuickJS, còn reactive graph, layout và render là Rust. Code Rust của app được đưa vào TSX qua một crate **nshm** (`#[native_module]`, `#[module]`, `#[class]`, `#[component]`). Change này chuyển giao diện sang **TSX trên nsh** (template `mixed`). Lõi đọc log vẫn là Rust, và người dùng không mất hành vi nào đang có.

Rủi ro lớn:
- Khoảng 39k trên 97k dòng code (96 file, gần như toàn bộ `src/app/` và `src/ui/`) gắn với GPUI và phải viết lại bằng TSX.
- nsh mới ở v0.8.1, chưa có cam kết ổn định.
- QuickJS là interpreter, chậm hơn nhiều so với code native cho việc nặng. Tài liệu cũng chưa nói chi phí mỗi lần TSX gọi sang Rust.

Vì vậy change này bắt đầu bằng một **spike có cổng go/no-go**. Nếu spike không đạt, change dừng ở đó và code chính không bị đụng tới.

## What Changes

- **Giai đoạn 0, spike (cổng go/no-go)**: dựng một app nsh `--template mixed` nhỏ. Crate nshm của nó dùng Line Index có sẵn. App mở file log 3.000.000 dòng và so hai cách hiện lưới log có tô màu (Syntax Color, Highlight Rule, Search):
  - (a) `<List>` trong TSX, mỗi ô lấy dòng từ một `#[class]` Rust;
  - (b) một `#[component]` Rust dùng `virtual_list`, đưa sang TSX thành `<LogGrid>`.

  Spike đo tốc độ cuộn, độ trễ khung hình và memory, rồi so với bản GPUI hiện tại. Nó cũng thử histogram trên Canvas, phím tắt, IME, async, nhúng vào GPUI qua `nsh-platform-gpui`, và build trên CI. Chỉ làm tiếp khi đạt ngưỡng trong design.md.
- **Giai đoạn 1, tách lõi khỏi GPUI**: tách phần không phụ thuộc UI thành crate `log_core` trong workspace Cargo. Phần này gồm index, parser, filter_index, remote, live, workspace, search, highlight, palette, column và các model.
  - Bỏ các kiểu GPUI đang rò vào lõi: `SharedString`, `Keystroke`/`Modifiers`, `Pixels`, `IconName`, `Rope` của `gpui-component`, `Hsla`/`Theme`.
  - App GPUI vẫn chạy như cũ trên `log_core`, nên giai đoạn này phát hành được độc lập.
- **Giai đoạn 2, view-model Rust không UI**: trạng thái và lệnh của từng màn hình được đưa ra khỏi `Entity`/`Context` của GPUI thành struct Rust thuần có test.
  - View-model nằm trong Rust chứ không viết lại bằng TS, để logic nặng không chạy trên QuickJS và test hiện có được giữ bằng `cargo test`.
- **Giai đoạn 3, crate nshm và giao diện TSX**:
  - Crate `ext/log-native` đưa view-model sang TSX dưới dạng `#[class]`/`#[module]`, với trạng thái là `Signal`/`global::<T>()`. Phần vẽ nặng (lưới log, có thể cả Time Histogram) là `#[component]` Rust nếu spike chọn cách (b).
  - Giao diện còn lại viết bằng TSX theo thứ tự: cửa sổ, sidebar và tab; Parsed View và Raw View; Time Histogram; Filter, Search và Highlight; Focus Pane và Floating Panel; dialog Server, Remote Picker và Settings; Command Palette và keymap.
  - Trong lúc chuyển, bundle TSX được nhúng vào app GPUI hiện tại qua `nsh-platform-gpui` nếu spike cho thấy dùng được. Nếu không, hai app chạy song song.
- **Giai đoạn 4, gỡ GPUI**:
  - Bỏ `gpui-pre`, `gpui-component`, `gpui-kit`.
  - Thay `VisualTestContext` trong khoảng 76 file test: logic chuyển sang test view-model Rust, còn luồng giao diện chuyển sang `nsh test` (`open("./App.tsx")`).
  - **BREAKING** cho build: cần CLI `nsh`, toolchain Rust, và `nsh.json`/`nsh.lock` cạnh `Cargo.toml`.
- Hành vi người dùng thấy được (các spec trong `openspec/specs/`) giữ nguyên. Những chỗ khác do control gốc (thanh tiêu đề, menu chuột phải, giao diện ô nhập) được ghi rõ trong design.md.

Ngoài phạm vi:
- Không thêm nền tảng mới (iOS, Android, Web, TUI) dù nsh hỗ trợ.
- Không chuyển lõi (Line Index, parser, Filter, Search, remote, live) sang TS.
- Không đổi Line Index, remote hay live tail, ngoài việc bỏ kiểu GPUI khỏi chúng.

## Domain changes

Change này không đổi thuật ngữ miền. Khi áp dụng, CONTEXT.md chỉ cần sửa các chỗ nhắc tới GPUI như một chi tiết hiện thực (nếu có), và thêm một ADR: "Giao diện viết bằng TSX trên Native Shell thay cho GPUI". ADR ghi lý do, kết quả spike, ranh giới TSX/Rust và cách chuyển dần.

## Capabilities

### New Capabilities
- `native-shell-ui`:
  - App chạy trên Native Shell ở macOS, Linux và Windows, giao diện viết bằng TSX.
  - Hành vi của các spec hiện có được giữ, cùng phím tắt, keymap người dùng và session cũ.
  - Hiệu năng cuộn và memory không kém bản GPUI.
  - Logic nặng nằm trong Rust, lõi không phụ thuộc framework UI.
  - Test không cần GPUI và TSX được kiểm kiểu.

### Modified Capabilities
<!-- Không có: hành vi của các spec hiện có giữ nguyên. -->

## Impact

- **Code**: toàn bộ `src/app/` (65/67 file) và `src/ui/` (19/21 file) được viết lại thành TSX, cộng các binding trong `ext/log-native`. `src/main.rs`, `src/theme.rs` và `src/keymap.rs` được viết lại. Các file lõi có kiểu GPUI được sửa: `index/file.rs`, `parser/text.rs`, `live/cached.rs`, `column.rs`, `extract.rs`, `model.rs`, `raw_view.rs`, `space_view.rs`, `view_data.rs`.
- **Ngôn ngữ và công cụ mới**: TypeScript/TSX (kiểm kiểu bằng `nsh check`), bundle bằng CLI `nsh` (Oxc, rolldown, ra bytecode `bundle.nshc`). Không cần Node.js.
- **Test**: khoảng 76 file test dùng harness GPUI được viết lại. Logic chuyển sang test view-model Rust, luồng giao diện chuyển sang `nsh test`. Test của lõi chỉ cần đổi `SharedString`.
- **Dependency**:
  - Thêm CLI `nsh` (≥ 0.8.1), và các crate nshm cho `ext/log-native` (`#[native_module]`, `Registry`). Dev thêm `nsh-testing`, `nsh-engine`.
  - Bỏ `gpui-pre`, `gpui-component`, `gpui-kit` ở giai đoạn 4.
  - `rfd` có thể được thay bằng dialog của nsh.
  - `keyring`, `russh` và `tokio` giữ nguyên trong Rust, nhưng cần xác minh cách chúng chạy cùng engine thread của nsh.
- **Build và phát hành**: chạy bằng `nsh run`, đóng gói bằng `nsh package`. Workflow trong `.github/` phải cài `nsh` và toolchain Rust. Binary của nsh chưa được ký.
- **Rủi ro**:
  - hiệu năng lưới log và histogram khi UI chạy trên QuickJS;
  - chi phí gọi TSX sang Rust chưa được tài liệu nói;
  - mô hình bàn phím, focus và bố cục khác GPUI;
  - nsh còn non (v0.8), có thể gặp lỗi framework.
