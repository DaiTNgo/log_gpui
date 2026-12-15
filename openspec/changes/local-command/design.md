## Context

`RemoteCommandSource` (`log_core/src/live/command.rs`, khoảng 720 dòng) đã có toàn bộ vòng đời của một lệnh làm nguồn log: Run và `Plan`, Restart, Restart on exit có backoff và dừng sau 5 lần thất bại nhanh, Resume By Time cho Command Preset, sửa lệnh tại chỗ (`Replace`), hàng đợi dòng khi Pause, và tách stdout/stderr thành `Stream`. Phần gắn với SSH chỉ gồm:

- lấy `RemoteSession` qua `supervise` (kết nối lại có backoff),
- `session.exec_stream(cmd)` trả các `ExecEvent::{Stdout, Stderr, Exited}`,
- `session.is_closed()` để phân biệt "mất kết nối" với "lệnh kết thúc".

Trên máy này không có kết nối nào bị mất. Tiến trình chỉ có thể kết thúc, hoặc bị app dừng.

Trong log_nsh, nguồn được lưu bằng `SourceSpec` (`saved.rs`). Remote Cache bị xoá khi thoát app (change live-remote-cache), và Live Log Space có Remote Command không bao giờ Warm hay Dormant (ADR-0026).

## Goals / Non-Goals

**Goals:**
- Local Command dùng chung logic Run với Remote Command, không chép lại 700 dòng.
- Dừng sạch cả cây tiến trình trên macOS và Windows.
- Không tự chạy lệnh khi mở app (ADR-0027).

**Non-Goals:**
- Pty, giữ màu, hay gõ vào stdin của lệnh.
- Terminal cho Live Log Space trên máy này.
- Công tắc "run on open" cho từng lệnh.
- Linux ngoài những gì đi kèm code Unix (app nhắm macOS và Windows).

## Decisions

### 1. Tách "nơi chạy lệnh" khỏi vòng đời Run

Thêm một seam trong `log_core/src/live/command.rs`:

```rust
trait CommandHost {
    async fn exec(&self, command: &str) -> Result<Box<dyn CommandRun>, ExecError>;
    fn is_lost(&self) -> bool;          // local: luôn false
}
trait CommandRun {
    async fn next(&mut self) -> Option<ExecEvent>;
    async fn stop(self: Box<Self>);     // SSH: đóng channel; local: dừng cả cây
}
```

`serve`, `pump`, `prepare` và `finish` chạy trên `CommandHost` thay vì `RemoteSession`. `RemoteCommandSource` bọc `RemoteSession` và vẫn đi qua `supervise`. `LocalCommandSource` dùng một `LocalHost` luôn sẵn sàng và gọi thẳng vòng `serve`, không qua `supervise`.

*Phương án khác*:
- Chép `command.rs` thành `local_command.rs`: bị loại vì mọi sửa sau này về Restart, Resume hay Replace sẽ phải làm hai lần.
- Coi máy này như một "Server" giả trong `RemoteHub`: bị loại vì kéo theo khái niệm kết nối, Reconnecting và Connection Details cho thứ không có kết nối, và trái với quyết định "máy này không phải Device".

### 2. Chạy qua shell của người dùng

- macOS: `$SHELL -lc "<lệnh>"`, không có `$SHELL` thì dùng `/bin/zsh`. Login shell (`-l`) để có PATH của nvm, rustup và Homebrew, giống khi người dùng gõ trong terminal.
- Windows: `pwsh -NoLogo -Command "<lệnh>"` nếu có `pwsh`, nếu không thì `powershell.exe`. Không dùng `-NoProfile`, để có PATH người dùng đặt trong profile.
- Thư mục chạy là ô Folder. stdin là `Stdio::null()`, stdout và stderr là hai pipe.

*Phương án khác*: tách lệnh thành argv và chạy thẳng không qua shell. Bị loại vì người dùng sẽ gõ `npm run dev && …`, pipe, hay biến môi trường như trong terminal.

### 3. Dừng cả cây tiến trình

- macOS: spawn với `CommandExt::process_group(0)`. Dừng bằng `killpg(pgid, SIGTERM)`, chờ 3 giây, rồi `SIGKILL`.
- Windows: tạo Job Object với `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, gán tiến trình vào job ngay sau khi spawn. Dừng bằng `TerminateJobObject`. Nếu app crash thì handle của job bị đóng và hệ điều hành dừng cả cây.
- Khi thoát app, `on_app_quit` dừng mọi Local Command và chờ tối đa 3 giây trước khi thoát.

*Phương án khác*: chỉ `child.kill()`. Bị loại vì `npm` hay `cargo` để lại `node` hay tiến trình đã build đang chiếm cổng.

### 4. Không tự chạy khi mở app

`LocalCommandSource` có cờ `start_stopped`. log_nsh đặt cờ này khi dựng lại nguồn từ `SourceSpec` đã lưu, và không đặt khi người dùng vừa thêm lệnh. Khi có cờ, source gửi `SourceStatus::Stopped` rồi chờ lệnh Run. Run dùng chung đường với Restart: `Plan::Manual`, tức một Generation mới từ dòng 1. Vì cache bị xoá khi thoát app, tab mở lại không có dòng cũ nào.

### 5. Bỏ mã ANSI trong `LineSplitter`

Bỏ các chuỗi CSI và OSC (`ESC [ … final`, `ESC ] … BEL/ST`) sau khi đã cắt thành dòng. Áp cho cả Local Command và Remote Command, vì Remote Command cũng có thể in màu (`docker compose logs`). `\r` ở cuối dòng cũng bị bỏ như hiện tại.

### 6. Lưu và tên

`SourceSpec::LocalCommand { command, folder, preset, restart_on_exit }`. Tên hiển thị là `$ <lệnh>`. Không có tên Device đứng trước, vì Live Log Space trên máy này không có Device.

### 7. Agent

`run_command` và các tool của agent-group chỉ thấy Run, Restart và Stop của một Local Command đã có. Không có tool hay Command nào nhận text lệnh từ agent để tạo Local Command. Một test kiểm rằng mọi Command liên quan tới Local Command mà nhận text lệnh đều bị đánh dấu "user only".

## Risks / Trade-offs

- [Chương trình gom output khi chạy qua pipe, ví dụ Python] → dialog có gợi ý `PYTHONUNBUFFERED=1` hoặc `-u`. Không ép pty, để giữ được Stream.
- [macOS: app crash thì cây tiến trình còn chạy mồ côi, vì không có thứ tương đương Job Object] → chấp nhận. Lần mở sau, Local Command ở trạng thái Stopped. Nếu Run báo cổng đã bị chiếm thì người dùng thấy rõ trong output.
- [Windows: tiến trình kịp sinh con trước khi được gán vào Job Object] → khoảng hở rất ngắn. Có thể spawn với `CREATE_SUSPENDED` rồi resume sau khi gán nếu thấy xảy ra thật.
- [Login shell chậm vì `.zprofile` nặng] → chỉ tốn một lần mỗi Run. Chấp nhận.
- [Tách seam `CommandHost` có thể làm vỡ Remote Command] → các test hiện có của `RemoteCommandSource` (Restart on exit, Resume By Time, Replace) phải chạy qua mà không sửa.
