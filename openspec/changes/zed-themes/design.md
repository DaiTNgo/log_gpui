## Context

- Màu của log_nsh nằm trong module `pal` của `crates/log_nsh/src/kit.rs`: khoảng 90 hằng `pub const X: u32`, vài hằng ghép (`RULER = SUNK`, `LV_INFO = FG2`) và hàm (`accent_a`, `hovered`, `tint`). Có khoảng 1.037 chỗ dùng `pal::` trong 35 file, đa số dạng `rgb(pal::X)`.
- Còn vài bảng màu viết cứng ngoài `pal`: `RULE_COLORS` (`filter_hl.rs`), `FIELD_BG`/`FIELD_FG` (`log_format_ui.rs`), màu trong `commands/tab.rs`.
- log_nsh chạy trên nsh, không phải gpui, nên không dùng được crate `theme` của Zed (vốn GPL). Chỉ dùng file JSON theme (MIT, theo `assets/themes/LICENSES` của Zed).
- Cài đặt nằm trong `settings.tsv` (`prefs.rs`); thư mục cấu hình là `picker::config_dir()` (`LOG_NSH_CONFIG_DIR` khi test).
- Quyết định đã có (2026-12-12): màu mang nghĩa (đỏ = lỗi, hổ phách = cảnh báo, accent = bấm được/đang chọn), INFO trung tính, Key slate, token trước. Lúc đó dark mode được hẹn làm change sau; change này đưa dark vào qua theme của Zed nhưng không thiết kế bộ màu tối riêng cho log_nsh.
- App chạy được trên Windows 11 Cloud PC không GPU (WARP): đổi theme không được làm chậm vẽ.

## Goals / Non-Goals

**Goals:**
- Mọi màu app tự vẽ đi qua token, đổi được lúc chạy.
- Đọc được mọi theme định dạng Zed v0.2.0, kể cả theme thiếu key.
- Map giữ nghĩa của màu như các quyết định đã chốt.
- Đổi theme áp dụng ngay, có xem trước, giữ qua khởi động lại.
- "log_nsh Light" giống hệt từng pixel màu hiện nay.

**Non-Goals:**
- Font, kích thước chữ, icon theme của Zed.
- Tự theo chế độ sáng/tối của hệ điều hành (để ngỏ, xem Open Questions).
- Trình sửa theme trong app; người dùng sửa JSON.
- Tô cú pháp code theo `syntax.*` của Zed ngoài các token Syntax Color của log.
- Theme riêng cho từng cửa sổ.

## Decisions

### 1. Token đọc lúc chạy: `static` nguyên tử, giữ tên cũ
Mỗi token thành `pub static X: Token`, với `Token` bọc một `AtomicU32` và có `get()`. Chỗ dùng đổi cơ học từ `pal::X` sang `pal::X.get()` (sed + `cargo check`). Token ghép (`RULER`, `LV_*`, `SYN_*` trỏ tới token khác) được ghi khi áp theme, không còn là alias lúc biên dịch.
- *Phương án khác:* `RwLock<Arc<Palette>>` toàn cục rồi `pal::cur().fg`. Bỏ vì mỗi lần vẽ cell phải lấy khoá và đổi tên mọi chỗ dùng. Truyền theme qua context: bỏ vì phải đụng chữ ký hàm ở 35 file.
- `Relaxed` là đủ: mọi token được ghi trước khi yêu cầu vẽ lại; một khung hình lẫn màu cũ và mới trong lúc đổi là chấp nhận được.

### 2. Phần đọc và map nằm ở log_core, thuần logic
Module `log_core::zed_theme` (tên `log_core::theme` đã có, là `AppTheme` của log_gpui):
- `ZedThemeFile` / `ZedTheme`: serde, mọi key trong `style` là `Option<String>` (map phẳng `HashMap<String, Option<String>>`, cộng `syntax` và `players`), để key lạ hay `null` không làm hỏng việc đọc.
- `parse_color("#RRGGBB" | "#RRGGBBAA") -> Option<u32 + alpha>`.
- `Tokens` (struct thường, một field mỗi token của app) và `map(theme, base) -> Tokens`.
- Không phụ thuộc UI, test bằng unit test với file JSON mẫu.

log_nsh chỉ còn: tìm file, giữ lựa chọn, ghi `Tokens` vào `pal`, yêu cầu vẽ lại.

### 3. Bảng map
Một bảng duy nhất (token của app → danh sách key Zed thử theo thứ tự → cách tính nếu không có), viết trong code và có test. Mốc chính:

| Token | Key Zed |
|---|---|
| `BG` | `editor.background` |
| `CHROME` | `title_bar.background`, rồi `tab_bar.background` |
| `DOCK` | `panel.background` |
| `SUNK`, `RULER` | `editor.gutter.background` |
| `CONSOLE` | `terminal.background` |
| `LINE` / `LINE_SOFT` / `LINE_FAINT` | `border` / `border.variant` / tính từ `border.variant` |
| `FG` / `FG2` / `MUTED` / `HINT`, `FAINT` / `GHOST` | `text` / `editor.foreground` / `text.muted` / `text.placeholder` / `text.disabled` |
| `ACCENT`, `ACCENT_TEXT` | `text.accent` |
| `ACCENT_RING` | `border.focused` |
| `ACCENT_ROW` | `players[0].selection` |
| `ACCENT_SOFT` / `ACCENT_BORDER` | `info.background` / `info.border` |
| `HOVER` / `ROW_HOVER` / `SELECTED` | `element.hover` / `ghost_element.hover` / `element.selected` |
| dòng hiện tại | `editor.active_line.background` |
| `FIND` / `FIND_CURRENT` | `search.match_background` / `search.active_match_background` |
| `ERROR*` / `WARN*` / `OK*` | `error`, `warning`, `success` cùng `.background`, `.border` |
| `ANSI[16]` / `ANSI_BG` | `terminal.ansi.{black..white}`, `bright_*` |
| `SCROLL_THUMB` | `scrollbar.thumb.background` |
| `LV_INFO` | `text` (không dùng `info`) |
| `SYN_KEY` | `syntax.comment.doc`, rồi `syntax.comment`, rồi `text.muted`; không dùng `property` |
| `SYN_NUMBER` | `syntax.number`, rồi `syntax.type`, `syntax.constant`, ANSI cyan |
| `SYN_STRING` | `syntax.string`, rồi ANSI green |
| `SYN_IDENT`, `SOURCE` | `syntax.function`, rồi `syntax.keyword`, `syntax.constructor`, ANSI magenta |
| `SYN_TIME` | `text.muted` |

Màu cú pháp lấy ứng viên đầu tiên đọc được trên nền (3:1) và có hue cách hue của `error` và `warning` ít nhất 25° (Key và Ident cách cả accent). Lý do: nhiều theme dùng cam/đỏ cho `number` hay `function` (One Light: `number` là `#ad6e25`; Ayu: `function` là `#ffb353`), sẽ phá luật "hổ phách chỉ cho cảnh báo".

`ROW_HOVER` và `SELECTED` không lấy `ghost_element.hover`/`element.selected` (trong One đó là xám đậm, mạnh quá cho một dòng log) mà tính từ `FG`/`ACCENT` trên nền.

Token không có key trong Zed (`ACCENT_HOVER`, `ACCENT_LIFT*`, `ACCENT_WASH*`, `ACCENT_OFF`, `WARN_INK`, `WARN_DOT`, `OK_DOT`, `BACKDROP*`, `CELL_LINE`, `SEP`, `CONTROL_EDGE`, `TRACK_OFF`, `KEPT`, `PLACEHOLDER`) được tính từ token gốc bằng pha màu với `BG`/`FG` hay thêm alpha, theo tỉ lệ đo được từ "log_nsh Light" hiện nay, để theme mặc định ra đúng giá trị cũ.
- Màu có alpha (`#5c79e266`) được trộn sẵn với nền nó nằm trên khi token cần màu đặc; token vốn có alpha (`BACKDROP`) giữ alpha.

Sau bảng map có một bước `readable`: nhiều theme dùng màu đỏ, vàng, xanh lá và accent cho chấm hay gạch chân chứ không cho chữ (Ayu Light: cảnh báo 1.9:1, accent 2.8:1). Mỗi màu chữ được trộn dần về `FG` (bước 5%) đến khi đạt ngưỡng trên mọi nền nó nằm lên: 7:1 cho `FG`, 4.5:1 cho chữ, 3:1 cho gợi ý. Hue giữ gần nguyên. `ACCENT` đạt 4.5:1 với `BG` thì chữ `BG` trên nút accent cũng đạt (cùng một cặp). Nền có chữ (`FIND*`, `ACCENT_ROW`, `SELECTED`, `HOVER`) thì kéo về `BG`. Test `text_reads_on_its_grounds_in_every_theme` đo 38 cặp trên cả 12 theme. "log_nsh Light" không qua bước này.

Nền dòng của quy tắc Highlight (`RULE_COLORS`, màu pastel người dùng chọn) trộn với `BG` ở 45% trên theme sáng và 20% trên theme tối, để chữ sáng vẫn đạt 4.5:1.

### 4. "log_nsh Light" là `Tokens` viết trong code, không phải JSON
Theme mặc định là hằng `Tokens` bằng đúng giá trị `pal` hiện nay. Nhờ vậy theme mặc định không qua bảng map và giống hệt từng màu (có test so sánh). Nó cũng là theme nền cho theme sáng thiếu key: key thiếu lấy luôn token của "log_nsh Light", không qua Zed.
- Theme nền cho theme tối là One Dark (map từ JSON đi kèm).

### 5. Theme đi kèm nhúng bằng `include_str!`
`one.json`, `ayu.json`, `gruvbox.json` và `LICENSES` đặt trong `crates/log_core/assets/themes/`, nhúng vào binary. Không cần đường dẫn lúc chạy, không lo cài đặt thiếu file.

### 6. Theme của người dùng
Quét `config_dir()/themes/*.json` lúc khởi động và mỗi lần mở danh sách Theme (rẻ, file nhỏ); không theo dõi file liên tục. Lỗi đọc giữ lại thành danh sách `(file, lý do)` để trang Appearance hiện. Tên trùng theme có sẵn: theme có sẵn thắng.

### 7. Lựa chọn lưu trong `settings.tsv`
Key `theme`, giá trị là tên theme; mặc định "log_nsh Light". Thêm `Kind` mới cho cài đặt có danh sách lựa chọn động (danh sách lấy lúc vẽ), hiện bằng một nút mở danh sách lọc được, dùng chung thành phần danh sách với "Theme: Select".

### 8. Áp theme và vẽ lại
nsh đọc màu lúc dựng phần tử, nên không có "vẽ lại" đơn thuần. `pal::apply(tokens)` ghi mọi token; `theme_ui` rồi tăng signal `ThemeState::generation`. Nội dung cửa sổ chính và các cửa sổ tách của Bottom View nằm trong `dynamic(...)` đọc signal đó, nên được dựng lại toàn bộ (bộ đệm dòng của grid nằm trong phần dựng lại nên cũng làm mới). Command Palette và danh sách theme đứng ngoài phần dựng lại, để ô nhập giữ được phím khi xem trước.

Mốc tick của gutter (`ERROR_MARK`/`WARN_MARK`) trước là màu, cũng là id để "next error" so sánh; giờ chúng là id cố định, còn màu vẽ lấy qua `file::mark_color` theo theme.

`RULE_COLORS` (màu mặc định của Highlight Rule mới) giữ nguyên: màu đó được lưu vào rule, thành màu người dùng chọn.

### 9. Highlight Palette theo `appearance`
`pal` giữ thêm `APPEARANCE` (sáng/tối); nơi gọi `palette_rgb(hue, shade, tone)` lấy `tone` từ đó thay vì `Tone::Light` cố định.

## Risks / Trade-offs

- [Đổi 1.037 chỗ dùng] → Đổi cơ học một lần bằng sed, `cargo check` bắt mọi chỗ sót (hằng cũ bị xoá nên không có chỗ dùng lặng lẽ). Làm trong commit riêng, không đổi hành vi.
- [Chỗ cần hằng lúc biên dịch: `const` dùng `pal::X`, pattern `match`] → Đổi các chỗ đó thành `fn` hoặc `static` đọc lúc chạy; liệt kê khi `cargo check`.
- [Theme cộng đồng có độ tương phản thấp, ví dụ level WARN khó đọc trên nền] → Không tự sửa màu của theme; chỉ đảm bảo chữ trên nền tô của Highlight Palette chọn tông đọc được (log_core đã có `text_tone`). Ghi lại nếu gặp.
- [Tính token phái sinh làm "log_nsh Light" lệch] → "log_nsh Light" không đi qua bảng map (Quyết định 4) và có test so từng token.
- [Một khung hình lẫn màu cũ/mới khi đổi] → Chấp nhận; chỉ xảy ra lúc người dùng chủ động đổi.
- [Màu viết cứng còn sót] → Task riêng: grep `0x[0-9A-F]{6}` ngoài `kit.rs` và test, đưa vào token hoặc ghi lý do giữ.
- [Giấy phép] → Chỉ nhúng JSON có trong `assets/themes/LICENSES` của Zed, kèm file đó; không chép code Zed.

## Migration Plan

Người dùng cũ không có key `theme` trong `settings.tsv` nên dùng "log_nsh Light", trông như cũ. Quay lại bản trước change này thì key `theme` thừa bị bỏ qua.

## Known gaps

- Màu Search Highlight đã tính lúc gõ Search (`Compiled::colors`) giữ tông cũ tới lần Search sau.
- Dựng lại cả cửa sổ làm mất trạng thái chỉ nằm trong phần tử (vị trí cuộn, focus) lúc đổi theme.
- Chỉ xem tận mắt One Dark trong app thật; các theme khác được kiểm qua test (map, luật hue) và test headless.

## Open Questions

- Có thêm lựa chọn "System" (theo sáng/tối của hệ điều hành, với một theme sáng và một theme tối) như Zed không? Đề xuất: change sau.
- Có cần một "log_nsh Dark" thiết kế riêng theo cùng quy tắc màu không, hay One Dark đủ làm theme tối mặc định?
