## Why

Chỉ tab đang mở mới đọc (rule 44): tab Live Log Space không được xem thì không đọc gì, và quay lại thì bắt kịp phần mới. Cách này nhẹ và dễ hiểu, nhưng người dùng không biết một tab khác vừa có dòng mới, và người trực ca không có cách giữ một service quan trọng tiếp tục được đọc khi đang xem chỗ khác. Ngày 2026-12-13 người dùng đã bác ý "Live Log Space luôn chạy nền" vì tốn bộ nhớ, CPU và khó hiểu ("tab đã đóng mà còn chạy thì tắt ở đâu"), và chốt: giữ rule 44, thêm một dấu "có dòng mới" rẻ, và Watch chỉ khi người dùng chủ động bật.

## What Changes

- **Dấu "có dòng mới"** trên tab Live Log Space không được xem: app chỉ hỏi kích thước file qua kết nối đang giữ, vài giây một lần, không đọc và không parse dòng nào. Dấu mất khi tab được xem.
- **Watch** (khái niệm mới): công tắc theo từng tab Live Log Space, bật từ menu chuột phải của tab hoặc nút trên status bar. Tab bật Watch tiếp tục đọc khi không được xem và đếm số dòng ERROR mới từ lần xem trước. Tối đa 3 tab bật Watch cùng lúc. Đóng tab thì Watch tắt. Watch giữ qua lần khởi động lại cùng tab.
- **Mỗi tab hiện tối đa một dấu** bên trái tên, theo thứ tự ưu tiên: Compare (từ change `compare-runs`) > Watch (con mắt, kèm số ERROR mới màu đỏ khi có) > "có dòng mới" > Live (chấm xanh, khi tab đang được xem).
- **Agent Tab theo rule 44** (change `agent-group-mcp`, ADR-0025): Agent Tab không được xem chỉ đọc trong lúc agent gọi, giữa các lời gọi là Warm/Dormant và không giữ kết nối tới Device. Hiện code giữ Log Space còn Agent Tab luôn được đọc; change này bỏ điều đó. Agent muốn nghe liên tục thì bật Watch: `open_tab` nhận `watch`, chung giới hạn 3 tab với người dùng.
- **Remote Command luôn đọc khi tab còn mở** (chốt 2026-12-15): lệnh không có file để đọc bù, ngừng đọc là mất dòng. Live Log Space có Remote Command tiếp tục đọc khi tab bị rời, hiện dấu Watch, không tính vào giới hạn 3, không tắt được ngoài cách đóng tab.
- **Rule 44 thành đúng trong code**: hiện mọi tab Live còn mở đều đọc; change này cho tab bị rời ngừng đọc và áp Warm Tab Budget (spec của change `memory-budget`), trước khi làm Watch.
- Không đổi: đóng tab cuối của Live Log Space thì ngừng đọc, bỏ Remote Cache và trả kết nối (spec `live-log-space`); tab không bật Watch và không có Remote Command thì không đọc gì khi không được xem.
- Ngoài phạm vi: thông báo hệ điều hành, âm thanh, Watch cho Static Log Space.

## Capabilities

### New Capabilities
- `tab-watch`: dấu "có dòng mới", Watch (bật/tắt, giới hạn 3, đếm ERROR mới, đọc khi không được xem, tắt khi đóng tab) và thứ tự ưu tiên dấu trên tab.

### Modified Capabilities
<!-- none: rule 44 stays; Watch is a named exception recorded in CONTEXT.md -->

## Impact

- `crates/log_nsh/src/live/` và `crates/log_core/src/live/`: hỏi kích thước file (`stat`) cho tab không được xem; cho tab Watch tiếp tục chạy reader khi tab bị rời; đếm ERROR theo LEVEL đã parse.
- `crates/log_nsh/src/state.rs` (rời tab, Warm/Dormant), `crates/log_nsh/src/warm` liên quan: tab Watch không thành Dormant khi rời.
- Thanh tab và menu chuột phải tab; status bar của Live Log Space.
- `crates/log_nsh/src/saved.rs`: lưu Watch theo tab.
- `crates/log_nsh/src/mcp/` (`groups.rs`, `target.rs`, `tools.rs`, `bridge.rs`): `watch` của `open_tab`, đọc bù trước khi chạy lời gọi trên Agent Tab Warm/Dormant; `state.rs` (`let_go_unless_tabbed`).
- Spec `agent-group` và `mcp-server` (đang nằm trong change `agent-group-mcp`, chưa archive): requirement mới được ghi ở `tab-watch`; task 5.6 sửa spec `agent-group` sau khi change kia archive.
- `CONTEXT.md`: rule 44 thêm ngoại lệ Watch; thuật ngữ Watch, New Lines Sign. Một ADR.
