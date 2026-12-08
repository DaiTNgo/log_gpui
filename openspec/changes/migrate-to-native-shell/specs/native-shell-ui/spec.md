## ADDED Requirements

### Requirement: App chạy trên Native Shell, giao diện viết bằng Rust
App SHALL dựng cửa sổ và mọi view bằng Native Shell ở macOS 14+, Windows 10 1809+ và Linux GTK 4.14+. Giao diện SHALL được viết hoàn toàn bằng Rust (template `rust` của nsh: `#[component]`, element và signal), không có TSX hay QuickJS. Bản phát hành SHALL NOT phụ thuộc `gpui-pre`, `gpui-component` hay `gpui-kit`.

#### Scenario: Cấu trúc app
- **WHEN** xem mã nguồn của bản phát hành
- **THEN** cửa sổ, sidebar, tab, dialog và panel được dựng bằng `#[component]` Rust của crate `log_nsh`, và cây phụ thuộc không có `quickjs`

#### Scenario: Build bản phát hành không có GPUI
- **WHEN** bản phát hành được build cho macOS, Windows hoặc Linux
- **THEN** `cargo tree` của binary không chứa `gpui-pre`, `gpui-component` hay `gpui-kit`

#### Scenario: Mở app trên từng nền tảng
- **WHEN** người dùng mở app trên macOS, Windows hoặc Linux
- **THEN** cửa sổ chính hiện sidebar, tab và Log Space của session trước, dùng control gốc của nền tảng đó

### Requirement: Giữ hành vi của các spec hiện có
Mọi requirement trong `openspec/specs/` SHALL vẫn đúng sau khi chuyển sang Native Shell. Requirement chỉ được coi là đúng khi có test hoặc kiểm tra thủ công ghi trong tasks. Một khác biệt chỉ được chấp nhận khi nó do control gốc của nền tảng (thanh tiêu đề, menu chuột phải, giao diện ô nhập, thanh cuộn) và đã được ghi trong design.md.

#### Scenario: Filter, Search và Highlight
- **WHEN** người dùng lọc theo Filter Value, tìm bằng Search và thêm Highlight Rule trong một Log Space
- **THEN** các dòng hiện ra, màu tô và số đếm giống hệt bản GPUI với cùng file và cùng thao tác

#### Scenario: Inspector và Focus Pane
- **WHEN** người dùng chọn một dòng để xem trong Inspector, chọn văn bản, rồi mở Focus Pane cho dòng đó
- **THEN** nội dung, vùng chọn và ngữ cảnh hiện ra như spec `inspector` và `context-sidebar` mô tả

### Requirement: Cuộn lưới log không chậm hơn bản GPUI
Khi cuộn Parsed View của một file 3.000.000 dòng đã index xong, thời gian dựng một khung hình ở p99 SHALL NOT vượt 16,7 ms, và SHALL NOT chậm hơn bản GPUI quá 10% trên cùng máy. Điều kiện đo là bản release, có Syntax Color, một Highlight Rule và một Search đang bật.

#### Scenario: Kéo thanh cuộn từ đầu tới cuối
- **WHEN** người dùng kéo thanh cuộn từ dòng đầu tới dòng cuối của file 3.000.000 dòng trong 2 giây
- **THEN** p99 thời gian khung hình không vượt 16,7 ms và mọi dòng hiện ra đều có màu đúng

#### Scenario: Cuộn bằng bàn phím
- **WHEN** người dùng giữ phím Page Down trong 5 giây
- **THEN** view theo kịp phím, không bỏ trống dòng nào quá một khung hình

### Requirement: Memory của view không tăng
Các giới hạn memory theo dòng trong spec `view-memory` SHALL vẫn đúng với view nsh. Phần memory mà lớp UI dùng thêm cho các ô đang hiện SHALL NOT tăng theo số dòng của file.

#### Scenario: Log Space 1 file 3.000.000 dòng trên nsh
- **WHEN** người dùng mở một Static Log Space với file 3.000.000 dòng và Indexing xong
- **THEN** malloc dùng thêm không quá 150MB so với trước khi mở

### Requirement: Giữ phím tắt và keymap của người dùng
Mọi lệnh có phím tắt trong bản GPUI SHALL có cùng phím tắt mặc định trên nsh. Keymap người dùng đã lưu SHALL được đọc và áp dụng mà không phải sửa.

#### Scenario: Keymap đã lưu từ bản GPUI
- **WHEN** người dùng mở bản nsh lần đầu với file keymap đã sửa ở bản GPUI
- **THEN** các phím đã đổi vẫn gọi đúng lệnh như trước

#### Scenario: Command Palette
- **WHEN** người dùng mở Command Palette và gõ tên một lệnh
- **THEN** lệnh hiện ra kèm phím tắt của nó, và chọn lệnh thì lệnh chạy

### Requirement: Đọc được session và settings của bản GPUI
Bản nsh SHALL đọc session, Projects, Device, Log Format, Highlight Rule và settings do bản GPUI lưu, mà không mất dữ liệu.

#### Scenario: Nâng cấp từ bản GPUI
- **WHEN** người dùng có session với 3 Project, 2 Device và các Log Space đang mở, rồi mở bản nsh
- **THEN** đủ Project, Device và Log Space hiện ra như trước; mật khẩu Device vẫn đọc được từ keyring

### Requirement: Lõi không phụ thuộc framework UI
Crate lõi (`log_core`) SHALL NOT phụ thuộc `gpui-pre`, `gpui-component`, `gpui-kit` hay crate nào của nsh. Index, parser, Filter, Search, Highlight, remote, live, workspace và view-model của các màn hình SHALL nằm trong crate đó.

#### Scenario: Build lõi riêng
- **WHEN** chạy `cargo tree -p log_core`
- **THEN** cây phụ thuộc không chứa crate GPUI hay crate nsh nào

### Requirement: Việc theo dòng log không chạy trên engine thread
Đọc dòng, parse, Filter, Search, Highlight, tô màu, đếm và tính histogram SHALL chạy ở thread nền, không chặn engine thread của nsh. View SHALL NOT giữ bản sao mọi dòng của một file hay Log Space. View chỉ giữ các dòng đang hiện, số đếm và kết quả đã tính.

#### Scenario: Search trên file lớn
- **WHEN** người dùng gõ một Search trong Log Space có file 3.000.000 dòng
- **THEN** việc quét chạy ở thread nền, có tiến độ, và view chỉ nhận số kết quả cùng các dòng đang hiện

#### Scenario: Đóng tab trả memory
- **WHEN** người dùng đóng tab của một Log Space
- **THEN** view-model của tab được giải phóng ngay khi đóng, và malloc trở về gần mức trước khi mở

### Requirement: Test và kiểm kiểu không cần GPUI
Logic của từng màn hình SHALL được test trên view-model Rust bằng `cargo test`. Các luồng giao diện chính SHALL được test bằng `nsh-testing`. `nsh check` SHALL qua không lỗi. Bộ test SHALL NOT dùng `VisualTestContext` hay `TestAppContext` của GPUI.

#### Scenario: Chạy bộ test
- **WHEN** chạy `cargo test` trên workspace và `nsh test` cho crate `log_nsh`
- **THEN** không test nào import `gpui`, và các test thay cho test GPUI cũ đều chạy

#### Scenario: Kiểm kiểu
- **WHEN** chạy `nsh check`
- **THEN** không có lỗi kiểu nào, kể cả `cargo check --all-targets` của crate `log_nsh`
