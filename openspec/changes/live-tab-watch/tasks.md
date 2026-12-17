## 0. Rule 44 trong code (trước mọi nhóm khác)

Đọc code ngày 2026-12-15 (`.scratch/devices-review/issues/03`): log_nsh chưa làm theo rule 44. `live/mod.rs` `tick` pump và build lại mọi Live Log Space còn tab mở, được xem hay không; chỉ đóng tab cuối mới dừng. Warm Tab Budget chỉ có trong Settings (`prefs.rs` `warmBudget`), chưa có code nào dùng; không có Warm/Dormant. Không có nhóm này thì Watch không có gì để làm ngoại lệ. Hành vi đã được spec trong change `memory-budget` (requirement "Rời tab giữ Line Index trong Warm Tab Budget") và spec `log-space-persistence` (khởi động: chỉ tab đang xem được đọc).

- [x] 0.1 `live/mod.rs` `tick`: chỉ pump và build Live Log Space của tab đang được xem (sau nhóm 3: cả tab Watch). Rời tab thì ngừng đọc ngay: dừng source và theo dõi Live Glob, giữ kết nối tới Device (`devices::release` chỉ khi đóng tab cuối, như hiện tại)
- [x] 0.2 Quay lại tab: đọc bù phần mới, không mất và không lặp dòng: Remote File từ Remote Cache rồi chỉ phần mới trên Device, Local Live File từ byte đã đọc; Live Glob quét lại một lần; file rotate hay bị cắt trong lúc rời thì có Break như khi đang xem
- [x] 0.3 Live Log Space có Remote Command (Decision 7): `tick` vẫn pump và build nó khi còn tab mở, được xem hay không; không vào Warm/Dormant; Agent Tab trên nó cũng đọc giữa các lời gọi (task 5.1)
- [x] 0.4 Warm Tab Budget trong log_nsh theo spec của `memory-budget`: tab bị rời giữ Line Index khi tổng còn vừa `warmBudget`, tab rời lâu nhất thành Dormant trước, 0 = Dormant ngay; áp cho mọi tab (Static và Live); Dormant chọn lại thì đọc lại như khi mở
- [x] 0.5 Khởi động: chỉ tab đang xem lúc thoát được đọc (spec `log-space-persistence`); tab Watch (nhóm 3) cũng được đọc ngay
- [x] 0.6 Test headless với FakeRemote: tab Live bị rời không tăng số dòng đã đọc; quay lại thì đủ dòng, không lặp; kết nối vẫn giữ khi rời, trả khi đóng tab cuối; Warm/Dormant theo budget. Sửa các test đang giả định tab không được xem vẫn đọc (ví dụ `tests/live.rs` bước "The menu of a Live Log Space not shown", `tests/spaces_sidebar_live_batch.rs`, test Focus Tab theo dòng mới)

## 1. Kiểm chứng

- [x] 1.1 Remote Command khi tab bị rời: đọc code (2026-12-15) cho thấy ngừng đọc là tắt lệnh và mất dòng; người dùng chốt phương án (a), Decision 7 trong design.md
- [ ] 1.2 Đo chi phí `stat` gom theo Device mỗi 5 giây với 10 tab mở trên 3 Device (sshd local)
- [x] 1.3 Viết ADR "Hidden Live tabs read nothing; Watch is opt-in"; sửa CONTEXT.md: rule 44 thêm hai ngoại lệ (tab Watch, và Live Log Space có Remote Command), định nghĩa Live Log Space nói theo, thuật ngữ Watch và New Lines Sign

## 2. Dấu có dòng mới

- [x] 2.1 Ghi kích thước mỗi file khi tab bị rời
- [x] 2.2 Nhịp 5 giây cho tab đang mở không được xem: `stat` gom mọi Remote File của một Device; kích thước đĩa cho Local Live File
- [x] 2.3 Dấu trên tab; mất khi xem; test headless với Device giả

## 3. Watch

- [x] 3.1 Cờ Watch trên tab; tab Watch giữ reader và Line Index khi bị rời, không vào Warm/Dormant
- [x] 3.2 Bật/tắt từ menu chuột phải tab và nút status bar; giới hạn 3 với thông báo
- [x] 3.3 Đếm ERROR theo LEVEL từ lần xem cuối; về 0 khi xem
- [x] 3.4 `saved.rs`: lưu Watch theo tab; đóng tab thì xoá
- [x] 3.5 Test: Watch đọc khi không xem; giới hạn 3; đóng tab trả kết nối; số ERROR
- [x] 3.6 Tab của Live Log Space có Remote Command: dấu Watch kèm tooltip, số ERROR mới; không tính vào giới hạn 3; menu tab không có bật/tắt Watch. Test: rời tab không mất dòng của lệnh

## 4. Dấu trên tab

- [x] 4.1 Một chỗ dấu cố định bên trái tên; thứ tự ưu tiên Compare > Watch > có dòng mới > Live; không đổi độ rộng tab. Dấu Compare chỉ làm khi change `compare-runs` có tab Compare; trước đó thứ tự bắt đầu từ Watch
- [ ] 4.2 Chạy test của các module đã đổi; GUI smoke: hai tab Live, một bật Watch

## 5. Agent Tab theo rule 44

- [x] 5.1 `state.rs` (`let_go_unless_tabbed`) và `live/`: Agent Tab không được xem, không Watch, không giữ việc đọc hay kết nối tới Device; Live Log Space chỉ còn Agent Tab như vậy ngừng đọc khi lời gọi MCP xong
- [x] 5.2 Agent Tab bị rời thành Warm/Dormant như tab người dùng, tính vào Warm Tab Budget; `View` của nó (Search, Filter, cột, hàng đang chọn, Focus Tab) được giữ
- [x] 5.3 `mcp/target.rs` và `bridge::on_ui_until`: lời gọi có đích là Agent Tab Warm/Dormant đọc bù rồi mới chạy; đánh dấu tab "đang được gọi" trong lúc lời gọi chạy
- [x] 5.4 `open_tab` nhận `watch`; Command bật/tắt Watch có đích là tab; lỗi khi đủ 3 kèm danh sách tab đang Watch; `get_state` và `list_tabs` ghi Watch của từng tab
- [x] 5.5 Mô tả tool: khi chờ một sự kiện xuất hiện, bật `watch`; không thì tab chỉ đọc bù khi được gọi; Log Space có Remote Command luôn đọc, không cần `watch`
- [x] 5.6 Spec `agent-group` (sửa thẳng trong change `agent-group-mcp`, chưa archive): sửa requirement "Agent Tab chạy khi không hiện", bỏ câu Log Space có Agent Tab được giữ trong bộ nhớ như tab đang mở; ADR-0025: bỏ ghi chú ngoại lệ tạm
- [x] 5.7 Test: giữa hai lời gọi không đọc; lời gọi kế tiếp đọc bù; view được giữ qua Dormant; `watch` bật thì đọc liên tục; đủ 3 thì mở không Watch

## Ghi chú triển khai (2026-12-15)

- Đã merge vào main (87653594, 2026-12-15). 21/21 bộ test liên quan pass trên main.
- Còn mở: 1.2 (đo `stat`), 4.2 (GUI smoke).
- Khác spec: thông báo bằng tiếng Anh như phần còn lại của app ("Already 3 tabs on Watch — turn Watch off on one of them first"). log_nsh chưa có Remote Cache (`.scratch/devices-review/issues/15`; đã làm trong `openspec/changes/live-remote-cache`, 2026-12-18): tab Live thành Dormant theo lại từ Starting Time / dòng cuối, dòng ngoài Live Window ghi trong lúc Dormant không được đọc lại; tab Live Warm giữ dòng trong bộ nhớ, tính vào budget.
- Agent Tab Warm vẫn giữ kết nối tới Device (source chỉ bị tạm dừng) cho tới khi thành Dormant.
- Sửa thêm: tick Default Logs của picker không còn thắng đường dẫn gõ tiếp (commit f5e08fa2).
