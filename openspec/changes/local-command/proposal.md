## Why

Khi phát triển, log thường nằm trong output của một chương trình chạy trên chính máy này (`npm run dev`, `cargo run`, `docker compose up`) chứ không nằm trong file. Hiện người dùng phải chạy `cmd 2>&1 | tee app.log` rồi mở `app.log` như Local Live File. Cách đó mất cột Stream (stdout/stderr), không có Restart, và để lại file rác. Remote Command đã giải quyết đúng bài toán này trên Device SSH. Local Command mang cùng mô hình đó về máy này.

## What Changes

- Thêm **Local Command**: một lệnh chạy trên máy này, qua shell mặc định của người dùng (`$SHELL -lc` trên macOS, PowerShell trên Windows), trong một thư mục được chọn. stdout và stderr của nó được đọc trong một Live Log Space phía "this computer", cạnh các Local Live File. Máy này không phải là một Device.
- Local Command theo cùng quy tắc với Remote Command:
  - Có Run và mỗi Run bắt đầu một Generation mới. Có Restart và Restart on exit (mặc định tắt, chờ lâu dần giữa các lần).
  - Có cột Stream, chạy không có terminal, stdin đóng ngay.
  - Có Command Preset (docker, kubectl, journalctl chạy local), Resume By Time cho preset chưa sửa, và sửa lệnh tại chỗ.
  - Có Live Window, Clear và Remote Cache.
  - Luôn đọc khi còn một tab của nó đang mở, giống Remote Command theo ADR-0026.
- Chạy qua pipe, không qua pty. Mã màu ANSI bị bỏ khỏi text. App không tự đặt biến môi trường nào; dialog có một gợi ý ngắn cho trường hợp dòng đến trễ vì chương trình tự gom output.
- **Không tự chạy khi mở app** (ADR-0027). Mở lại app thì tab của nó hiện trạng thái "Stopped" và nút Run, không có dòng nào, vì Remote Cache bị xoá khi thoát app. Lệnh chỉ chạy khi người dùng bấm.
- Đóng tab cuối của Log Space hoặc thoát app thì dừng **cả cây tiến trình** mà lệnh đã khởi động: process group trên macOS, Job Object trên Windows.
- Thêm Local Command từ dialog New Log Space, khi chọn Live và phía "this computer": ô **Command** và ô **Folder** (mặc định là thư mục của Project nếu có, nếu không thì home). Local Command cũng hiện trong Recent Opens.
- Live Log Space trên máy này vẫn không có Terminal.
- Agent (MCP):
  - Có quyền đọc thì đọc được các dòng.
  - Có "Allow control" thì được Run, Restart và Stop một Local Command do người dùng đã thêm.
  - **Không bao giờ** được thêm Local Command với lệnh do agent tự viết, theo ADR-0025.

## Capabilities

### New Capabilities
- `local-command`: Local Command, gồm cách thêm, Run, Restart, Stop, không tự chạy khi mở app, dừng cả cây tiến trình, pipe và bỏ ANSI, luôn đọc khi tab mở, và quyền của agent.

### Modified Capabilities
- `live-log-space`: "Một Live Log Space chỉ lắng nghe ở một nơi" giờ gồm cả Local Command ở phía máy này. "Thao tác chỉ của Remote File" (Live Window, Clear, "N lines held") áp cho cả Local Command.
- `terminal`: "Terminal chỉ có ở Live Log Space có Device" ghi rõ Live Log Space trên máy này, kể cả khi có Local Command, cũng không có Terminal.

## Impact

- `log_core/src/live/command.rs`: tách phần Run, Restart, Restart on exit, Resume By Time và hàng đợi dòng ra khỏi phần chạy qua SSH, để một `LocalCommandSource` dùng chung. Chạy tiến trình local bằng `tokio::process`, đặt process group hoặc Job Object khi spawn.
- `log_core/src/live/splitter.rs`: bỏ mã ANSI khỏi dòng (dùng cho cả Remote Command nếu đơn giản).
- `log_nsh`:
  - `saved.rs`: thêm `SourceSpec::LocalCommand { command, folder }` và cách lưu.
  - `live/mod.rs`, `live/watch.rs`, `disk_sweep.rs`, `space_cleanup.rs`, `mcp/groups.rs`: xử lý loại nguồn mới.
  - Dialog New Log Space, Recent Opens, trạng thái "Stopped" và nút Run.
- Windows: cần API Job Object (qua `windows-sys` hoặc crate đã có trong cây phụ thuộc).
- Glossary đã cập nhật trong CONTEXT.md (Local Command, Remote Command, Run, Live Window, Watch, rule 24, rule 44). ADR-0026 và ADR-0027 đã ghi quyết định.
