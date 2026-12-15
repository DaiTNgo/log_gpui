## 1. Seam CommandHost trong log_core

- [ ] 1.1 Thêm `CommandHost` và `CommandRun` vào `log_core/src/live/command.rs` (design 1). Chuyển `serve`, `pump`, `prepare` và `finish` sang dùng chúng, `session.is_closed()` thành `host.is_lost()`
- [ ] 1.2 `SshHost` bọc `RemoteSession` và `ExecStream`. `RemoteCommandSource` vẫn đi qua `supervise`. Các test hiện có của Remote Command (Restart on exit, Resume By Time, Replace, Pause) phải chạy qua mà không sửa

## 2. Chạy tiến trình local

- [ ] 2.0 Thêm feature `process` cho `tokio` trong `log_core/Cargo.toml`. Trên Windows thêm `windows-sys` (feature `Win32_System_JobObjects`, `Win32_Foundation`, `Win32_System_Threading`), ưu tiên phiên bản đã có trong `Cargo.lock`
- [ ] 2.1 `LocalHost::exec`: dựng lệnh shell theo hệ điều hành (`$SHELL -lc`, fallback `/bin/zsh`; `pwsh`/`powershell.exe -NoLogo -Command`), đặt thư mục chạy, stdin null, stdout/stderr pipe. Đọc hai pipe thành `ExecEvent::Stdout/Stderr`, và `Exited(code)` khi tiến trình kết thúc
- [ ] 2.2 macOS: `process_group(0)` khi spawn. `stop()` gửi `killpg` SIGTERM, chờ 3 giây rồi SIGKILL. Test: một script sinh tiến trình con `sleep`, sau `stop()` không còn tiến trình nào của group
- [ ] 2.3 Windows: Job Object có `KILL_ON_JOB_CLOSE`, gán ngay sau khi spawn. `stop()` gọi `TerminateJobObject`. Test tương tự 2.2 với `Start-Sleep` (chỉ chạy trên Windows)
- [ ] 2.4 `LocalCommandSource: LineSource` dùng vòng `serve` với `LocalHost`, không qua `supervise`. Có cờ `start_stopped`: gửi `SourceStatus::Stopped` rồi chờ `SourceCommand::Restart` mới chạy Run đầu tiên (`Plan::Manual`)

## 3. Bỏ mã ANSI

- [ ] 3.1 `LineSplitter` bỏ chuỗi CSI và OSC khỏi mỗi dòng. Unit test: màu, đậm, xoá dòng (`ESC[2K`), OSC tiêu đề, chuỗi bị cắt ngang giữa hai lần đọc
- [ ] 3.2 Áp cho cả Remote Command. Kiểm test Resume By Time vẫn đọc đúng timestamp ở đầu dòng

## 4. Mô hình và lưu trong log_nsh

- [ ] 4.1 `SourceSpec::LocalCommand { command, folder, preset, restart_on_exit }` trong `saved.rs`. Tên `$ <lệnh>`. Đọc session cũ không có loại này vẫn bình thường
- [ ] 4.2 Rule 24 và "chỉ lắng nghe ở một nơi": Local Command chỉ vào Live Log Space trên máy này. Live Log Space của Device hiện mờ với lý do khi thêm. Chặn trùng lệnh và thư mục trong cùng Log Space
- [ ] 4.3 Xử lý loại nguồn mới trong `live/mod.rs`, `live/watch.rs` (luôn đọc, dấu Watch, không tính vào 3), `disk_sweep.rs`, `space_cleanup.rs` và `mcp/groups.rs`
- [ ] 4.4 Dựng lại từ session đã lưu thì đặt `start_stopped`. Thêm mới thì chạy ngay
- [ ] 4.5 `on_app_quit` dừng mọi Local Command và chờ tối đa 3 giây

## 5. Giao diện

- [ ] 5.1 Dialog New Log Space, khi chọn Live và phía "this computer": ô Command, ô Folder (mặc định thư mục Project, nếu không có thì home), chọn Command Preset, Restart on exit (tắt), và gợi ý về output bị gom
- [ ] 5.2 Recent Opens ghi và mở lại Local Command cùng thư mục
- [ ] 5.3 Trạng thái "Stopped" và nút Run trên status bar và trong File View. "Exited (code N)" và Restart như Remote Command. Clear và Live Window hiện khi Log Space có Local Command
- [ ] 5.4 Kiểm tra Live Log Space có Local Command không có tab Terminal, và ⌃` không mở gì

## 6. Agent

- [ ] 6.1 Run, Restart và Stop của Local Command là Command của Command Palette, chạy được với "Allow control"
- [ ] 6.2 Không tool hay Command nào nhận text lệnh từ agent để thêm hoặc sửa Local Command. Thêm test liệt kê các Command liên quan tới Local Command và kiểm rằng Command nào nhận text lệnh đều bị từ chối với agent

## 7. Kiểm tra

- [ ] 7.1 Test tích hợp (`cargo test --test` riêng): thêm `$ sh -c 'echo a; echo b >&2; exit 3'`, kiểm dòng, Stream, "Exited (code 3)" và Restart tạo Generation mới
- [ ] 7.2 Test mở lại: lưu session có Local Command, dựng lại, kiểm trạng thái Stopped và không có tiến trình nào được tạo cho tới khi gửi Run
- [ ] 7.3 Chạy GUI thử với `npm run dev` của một project mẫu: đóng tab thì cổng được giải phóng
