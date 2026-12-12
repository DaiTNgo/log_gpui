## 1. Đọc và map theme ở log_core

- [ ] 1.1 Thêm `crates/log_core/assets/themes/` với `one.json`, `ayu.json`, `gruvbox.json` và `LICENSES` lấy từ `assets/themes/` của repo Zed (ghi commit nguồn trong README ngắn cạnh đó)
- [ ] 1.2 Tạo module `log_core::theme`: kiểu serde cho file theme Zed v0.2.0 (`style` là map phẳng `Option<String>`, cộng `syntax`, `players`), `parse_color` cho `#RRGGBB`/`#RRGGBBAA`; test với file đi kèm và với key `null`/thiếu/lạ
- [ ] 1.3 Định nghĩa `Tokens` (một field cho mỗi token hiện có trong `pal`, cùng `appearance`) và hằng `LOG_NSH_LIGHT` bằng đúng giá trị `pal` hiện nay
- [ ] 1.4 Viết bảng map key Zed → token theo design (cả luật giữ nghĩa: INFO = `text`, Key không lấy `syntax.property`), lấp key thiếu từ theme nền (log_nsh Light cho sáng, One Dark cho tối), tính token phái sinh theo tỉ lệ đo từ log_nsh Light
- [ ] 1.5 Test: map One Light ra INFO ≠ `info`, Key không đỏ; theme chỉ có 3 key vẫn đủ token; mọi theme đi kèm map được không lỗi
- [ ] 1.6 Danh mục theme: theme có sẵn (log_nsh Light + 11 theme nhúng) và theme quét từ một thư mục, trả về danh sách theme và danh sách lỗi `(file, lý do)`; theme người dùng trùng tên bị ghi là bị che; test với thư mục tạm có file hỏng

## 2. Đưa `pal` sang token đọc lúc chạy (không đổi hành vi)

- [ ] 2.1 Trong `kit.rs`, thêm kiểu `Token` (bọc `AtomicU32`, `get()`), đổi mỗi `pub const X: u32` thành `pub static X: Token` khởi tạo bằng giá trị cũ; đổi `ANSI`/`ANSI_BG` thành mảng token; đổi alias (`RULER`, `LV_*`, `SYN_*`, `SOURCE`) thành token riêng
- [ ] 2.2 Đổi mọi chỗ dùng `pal::X` thành `pal::X.get()` bằng sed; sửa các chỗ `cargo check` báo (hằng `const` dùng `pal`, `match` trên màu)
- [ ] 2.3 Đưa `RULE_COLORS` (`filter_hl.rs`), `FIELD_BG`/`FIELD_FG` (`log_format_ui.rs`) và màu viết cứng ở `commands/tab.rs` vào token; grep `0x[0-9A-Fa-f]{6}` ngoài `kit.rs` và test để chắc không còn sót
- [ ] 2.4 Chạy test của log_nsh liên quan tới `ansi.rs`, `filter_hl.rs`, `grid.rs` và test so `LOG_NSH_LIGHT` với giá trị token khởi tạo; mở app xem nhanh màn hình chính không đổi

## 3. Áp theme lúc chạy

- [ ] 3.1 `pal::apply(&Tokens)`: ghi mọi token, `APPEARANCE`, tăng `GENERATION`, yêu cầu mọi cửa sổ (kể cả Focus Pane đã tách) vẽ lại
- [ ] 3.2 Cho các bộ nhớ đệm có màu đã tính (dòng tô cú pháp, Value Colors, ANSI đã map, Highlight Rule mặc định) so `GENERATION` và tính lại khi đổi
- [ ] 3.3 Highlight Palette lấy `Tone` từ `pal::APPEARANCE` thay vì cố định `Tone::Light`
- [ ] 3.4 Lúc khởi động: đọc key `theme` từ `settings.tsv`, quét `config_dir()/themes/`, áp theme; không tìm thấy thì dùng log_nsh Light, báo một lần, giữ nguyên tên đã chọn

## 4. Chọn theme

- [ ] 4.1 Thêm `Kind` cho cài đặt có danh sách lựa chọn động trong `prefs.rs`; thêm cài đặt `theme` (mặc định "log_nsh Light")
- [ ] 4.2 Thêm trang Appearance đứng đầu Settings, chứa Theme (nút mở danh sách lọc được, nhóm Light/Dark, ghi nguồn), dấu đã đổi, nút ↺, và danh sách file theme lỗi kèm lý do; Theme tìm được bằng Search settings
- [ ] 4.3 Thêm lệnh "Theme: Select" vào Command Palette: danh sách như trên, di chuyển là xem trước, Esc trả theme cũ, Enter chọn và lưu
- [ ] 4.4 Cập nhật test của Settings (thứ tự trang, tìm "theme") và của Command Palette (lệnh mới)

## 5. Kiểm tra

- [ ] 5.1 Chạy test của log_core `theme` và các test log_nsh đã chạm; mở app, đổi qua One Light, One Dark, Gruvbox Dark, Ayu Mirage; xem Main View, Bottom View, Terminal có ANSI, Settings, hộp thoại, Marker và dòng ERROR/WARN
- [ ] 5.2 Bỏ một file theme cộng đồng (ví dụ Catppuccin của Zed) và một file hỏng vào `themes/`, kiểm tra danh sách và thông báo lỗi; xoá file của theme đang chọn rồi mở lại app
