## Why

Một request trong hệ thống microservice đi qua nhiều service trên nhiều máy. Hiện mỗi Live Log Space chỉ theo một Device (L22), nên người dùng phải mở một Live Log Space cho mỗi Device rồi chuyển qua lại giữa các tab để nối các dòng của cùng một sự việc trong đầu. Nghiên cứu (`docs/research/log-debugging-user-behavior.md`) cho thấy gộp nhiều nguồn vào một dòng thời gian là nhu cầu số một khi debug, và "go back and forth between multiple windows" là chỗ người dùng than phiền (Barik, §5.3.1). Người dùng đã chốt hướng này ngày 2026-12-13.

## What Changes

- **BREAKING (quy tắc):** một Live Log Space SHALL được theo Remote File, Live Glob và Remote Command trên **nhiều Device**, trên cùng một dòng thời gian. Bỏ L22 "One Device Per Live Log Space". File local trên máy này cũng trộn được với file trên Device (sửa ngày 2026-12-15, xem design.md quyết định 8), ví dụ output của `flutter run` ghi ra file cạnh log backend trên server; file local được nhóm dưới nơi "this computer" và có độ lệch giờ như một Device.
- **Độ lệch giờ của Device** (khái niệm mới): mỗi Device trong một Live Log Space có một độ lệch giờ, mặc định 0, đặt tay theo bước 100 ms. Thời gian của mọi dòng từ Device đó được cộng độ lệch trước khi xếp lên dòng thời gian. L8 đổi từ "không bao giờ chỉnh giờ" thành "không tự chỉnh giờ; chỉ chỉnh theo độ lệch người dùng đặt".
- Ô TIMESTAMP của dòng đã chỉnh hiện thêm độ lệch (ví dụ `+1.20s`), và có công tắc "Giờ như trong file" để xem giờ gốc.
- **Sources** của một Live Log Space: danh sách file/glob/lệnh, mỗi mục ghi Device, trạng thái kết nối và độ lệch giờ; bỏ tick một mục thì dòng của nó không hiện trong view nhưng vẫn được đọc.
- Bộ chọn file cho thêm file của bất kỳ Device nào vào một Live Log Space; tên gợi ý của file trên Device khác kèm tên Device (`app.log@prod-2`) khi trùng tên.
- Status bar ghi các Device của space ("Live · prod-1, prod-2" hoặc "Live · 3 Devices"); mất kết nối một Device chỉ vẽ Break cho file của Device đó.
- Terminal của Live Log Space nhiều Device chạy trên Device của dòng đang chọn, hoặc hỏi Device khi không có dòng nào được chọn (sửa rule 52).
- Terminal không chạy lệnh trên máy này: dòng của file local không chọn nơi chạy, và Live Log Space chỉ có file local không có Terminal.
- Ngoài phạm vi: tự đoán độ lệch giờ (ví dụ "căn theo req 8812"), timezone, chạy lệnh trên máy này.

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `live-log-space`: bỏ yêu cầu "chỉ lắng nghe ở một nơi", thêm yêu cầu theo nhiều Device, Sources, độ lệch giờ của Device và Terminal chọn Device.

## Impact

- `crates/log_nsh/src/live/` (`mod.rs`, `picker.rs`, `ui.rs`, `held.rs`): bỏ kiểm tra một Device khi thêm file; mỗi source giữ Device của nó; Sources panel.
- `crates/log_core/src/live/` (`supervisor.rs`, `remote.rs`, `resume.rs`): một supervisor/kết nối cho mỗi Device của space thay vì một cho cả space; Break "disconnected" theo Device.
- `crates/log_core/src/timeline.rs` và nơi xếp dòng theo thời gian: cộng độ lệch giờ của Device khi so thời gian.
- `crates/log_nsh/src/saved.rs`: lưu Device và độ lệch giờ theo từng source; đọc được session cũ (một Device cho cả space).
- `crates/log_nsh/src/terminal.rs`: chọn Device để chạy.
- `CONTEXT.md`: Live Log Space, L8, L22, rule 52, thuật ngữ mới Clock Offset; một ADR mới.
