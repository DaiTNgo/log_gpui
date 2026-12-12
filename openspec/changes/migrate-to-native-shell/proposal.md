## Why

Giao diện của app hiện viết trên GPUI (`gpui-pre`) cùng `gpui-component` và `gpui-kit`. GPUI tự vẽ mọi thứ bằng GPU. Vì vậy app không có control gốc của hệ điều hành (menu, ô nhập, cuộn, accessibility), và mỗi chi tiết giao diện đều phải tự làm và tự giữ.

Native Shell (nsh, https://nsh.dev) là framework UI của cùng nhóm làm `gpui-component`. Nó dựng view gốc của từng nền tảng: AppKit/CoreText trên macOS, GTK 4/Pango trên Linux, Win32/DirectWrite trên Windows. Change này chuyển giao diện sang **nsh viết hoàn toàn bằng Rust** (template `rust`: `#[component]`, element, signal). Không dùng TSX hay QuickJS. Lõi đọc log vẫn là Rust, và người dùng không mất hành vi nào đang có.

Lựa chọn Rust thuần (thay vì template `mixed` với TSX) dựa trên spike: với TSX, lưới log phải kéo dữ liệu qua ranh giới JS–Rust (60 dòng có span màu tốn khoảng 1 ms chỉ để tạo object trong QuickJS) và `<List>` TSX vượt xa ngưỡng 16,7 ms. Rust thuần bỏ ranh giới đó và giữ test hiện có bằng `cargo test`. Đổi lại, mất hot-reload khoảng 120 ms của TSX: sửa giao diện phải build lại.

Rủi ro lớn:
- Khoảng 39k trên 97k dòng code (96 file, gần như toàn bộ `src/app/` và `src/ui/`) gắn với GPUI và phải viết lại.
- nsh mới ở v0.8.1, chưa có cam kết ổn định.
- Nhiều widget chưa được thử trong nsh Rust: cột co giãn, cuộn ngang theo dòng dài nhất, chọn văn bản nhiều dòng, menu, dialog, thả file.
- `russh` với RSA xung đột với `quickjs-jit-stdlib` mà CLI `nsh` luôn kéo vào (cần patch hoặc bỏ RSA).

Vì vậy change này bắt đầu bằng **spike có cổng go/no-go**. Nếu spike không đạt, change dừng ở đó và code chính không bị đụng tới.

## What Changes

- **Giai đoạn 0, spike (cổng go/no-go)**: một app nsh `--template rust` nhỏ dùng Line Index có sẵn, mở file 3.000.000 dòng với `virtual_list` có tô màu (Syntax Color, Highlight Rule, Search), histogram 2.000 cột, phím tắt, IME, async và `russh`. So với baseline GPUI. Phần đã đo headless và phần còn phải kiểm trên cửa sổ thật được liệt kê trong tasks.
- **Giai đoạn 1, tách lõi khỏi GPUI**: crate `log_core` trong workspace Cargo (index, parser, filter_index, remote, live, workspace, search, highlight, palette, column và các model). Bỏ các kiểu GPUI rò vào lõi: `SharedString`, `Keystroke`/`Modifiers`, `Pixels`, `IconName`, `Rope`, `Hsla`/`Theme`. App GPUI vẫn chạy như cũ nên phát hành được độc lập.
- **Giai đoạn 2, view-model Rust không UI**: trạng thái và lệnh của từng màn hình ra khỏi `Entity`/`Context` của GPUI thành struct Rust thuần có test.
- **Giai đoạn 3, giao diện Rust trên nsh**: crate `log_nsh` dựng cửa sổ, sidebar, tab, Parsed/Raw View, Filter/Search/Highlight, Bottom View, dialog và Settings, dùng chung view-model với bản GPUI. Bản nsh chạy như binary thứ hai song song với `log_gpui` trên cùng thư mục dữ liệu (không nhúng vào GPUI: `gpui-pre` không khớp `gpui-fast` của nsh).
- **Giai đoạn 4, gỡ GPUI**: bỏ `gpui-pre`, `gpui-component`, `gpui-kit`. Thay `VisualTestContext` trong khoảng 76 file test bằng test view-model và `nsh-testing`. **BREAKING** cho build: cần CLI `nsh`.
- Hành vi người dùng thấy được (các spec trong `openspec/specs/`) giữ nguyên, trừ Time Histogram: nó đã bỏ khỏi thiết kế (2026-12-08) nên bản nsh không có. Khác biệt do control gốc được ghi trong design.md.

Ngoài phạm vi:
- Không thêm nền tảng mới (iOS, Android, Web, TUI) dù nsh hỗ trợ.
- Không đổi Line Index, remote hay live tail, ngoài việc bỏ kiểu GPUI khỏi chúng.

## Domain changes

Không đổi thuật ngữ miền. Khi áp dụng, CONTEXT.md chỉ sửa các chỗ nhắc GPUI như chi tiết hiện thực, và thêm một ADR: "Giao diện viết bằng Rust trên Native Shell thay cho GPUI" (lý do, kết quả spike, cách chuyển dần).

## Capabilities

### New Capabilities
- `native-shell-ui`:
  - App chạy trên Native Shell ở macOS, Linux và Windows, giao diện viết bằng Rust.
  - Hành vi của các spec hiện có, phím tắt, keymap người dùng và session cũ được giữ.
  - Hiệu năng cuộn và memory không kém bản GPUI.
  - Lõi không phụ thuộc framework UI; test không cần GPUI.

### Modified Capabilities
<!-- Không có: hành vi của các spec hiện có giữ nguyên. -->

## Impact

- **Code**: toàn bộ `src/app/` và `src/ui/` được viết lại thành `log_nsh`; `main.rs`, `theme.rs`, `keymap.rs` viết lại. Các file lõi có kiểu GPUI được sửa (đã làm ở giai đoạn 1).
- **Test**: khoảng 76 file test dùng harness GPUI được viết lại: logic sang test view-model, luồng giao diện sang `nsh-testing`.
- **Dependency**: thêm CLI `nsh` và crate `nsh-*` 0.8.1 (không phải 0.1 như tài liệu). Bỏ `gpui-pre`, `gpui-component`, `gpui-kit` ở giai đoạn 4. `rfd` có thể thay bằng dialog của nsh. `keyring`, `russh`, `tokio` giữ nguyên; `russh`+RSA cần quyết định (xem Rủi ro).
- **Build và phát hành**: `nsh run`, `nsh package`; workflow `.github/` cài `nsh`. Binary nsh chưa được ký. Linux cần GTK 4.14+ và glibc 2.39 (best effort như hiện nay).
