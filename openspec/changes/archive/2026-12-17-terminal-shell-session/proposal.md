## Why

Trong Terminal của một Live Log Space, mỗi dòng `!` mở một exec channel SSH mới (`terminal::run_now` → `engine::run_steps` → `Remote::exec` → `Session::exec_stream`). Vì vậy Terminal không nhớ gì giữa các lệnh: `!cd /var/log` xong thì `!ls` vẫn chạy ở thư mục đăng nhập; `!export LEVEL=debug`, `!source venv/bin/activate` hay `!alias ll='ls -la'` đều mất ngay sau lệnh đó; alias và function trong `~/.bashrc` cũng không có. Người dùng muốn Terminal hành xử như một shell riêng đang mở trên Device.

Phím Tab hiện chỉ dùng cho danh sách lệnh `/`. Ở dòng `!` nó không làm gì, trong khi trên shell thật người dùng quen gõ `tail -f /var/lo⇥` để shell điền nốt.

## What Changes

- **Một shell riêng cho mỗi Device của Terminal:** dòng `!` đầu tiên trên một Device mở một shell sống lâu trên Device đó, qua một channel SSH có PTY như Device Shell. Mọi dòng `!` sau trên Device đó chạy trong chính shell ấy, nên thư mục, biến môi trường, `export`, `source`, alias và function đều được giữ như trong một shell thật.
- Shell nạp file rc của user (`~/.bashrc`, `~/.zshrc`…) như khi ssh vào. Những gì rc in ra lúc khởi động bị bỏ, không vào console. Dòng gõ trong Terminal không được ghi vào file history trên Device.
- Shell chạy trên PTY: lệnh thấy terminal (màu, `sudo` hỏi mật khẩu, `read`), ⌃C là ⌃C thật, và trong lúc lệnh chạy, dòng gõ vào ô nhập được gửi cho lệnh làm input. Console vẫn là danh sách dòng, nên chương trình toàn màn hình (`top`, `vim`) vẫn không dùng được; Device Shell mới là chỗ cho chúng. Pager là `cat` để `git log` không chờ phím.
- Shell sống trong lần chạy này của app, cho tới khi Log Space bị đóng hoặc app thoát. Không gì của nó được ghi ra file.
- **Shell chết** (mất kết nối, `!exit`, bị giết khi Stop): dòng `!` kế tiếp mở shell mới, `cd` về thư mục cũ, và console ghi một dòng "Shell restarted on prod-2; variables and aliases were lost".
- **Stop (⌃C):** ngắt các tiến trình con của shell. Nếu sau 2 giây lệnh chưa dừng (ví dụ một vòng `while` chạy ngay trong shell), Terminal giết shell, mở shell mới ở thư mục cũ, và báo state đã mất.
- **Prompt ghi thư mục:** `prod-2 ~/app ›`, cắt ở giữa khi dài, đầy đủ trong tooltip.
- **Tab hoàn thành dòng `!`:** từ ở vị trí lệnh thì hoàn thành tên lệnh (kể cả alias và function của shell riêng), các từ khác thì hoàn thành đường dẫn theo thư mục của shell. Một kết quả thì điền luôn; nhiều kết quả thì điền phần chung dài nhất và mở danh sách như danh sách `/`.
- Terminal Command (`/…`), kể cả bước shell trong script của nó và `/launch`, không chạy trong shell riêng và chạy như hiện nay: script viết một lần cho mọi Device (rule 52), không được phụ thuộc state user đã gõ.
- Login shell không theo cú pháp POSIX (fish, csh): Terminal chạy mỗi dòng `!` như hiện nay, không nhớ gì, và báo một lần.

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `terminal`: thêm requirement "Mỗi Device một shell riêng của Terminal", "Stop trong shell riêng" và "Tab hoàn thành dòng shell"; sửa "Prompt ghi tên Device" để prompt ghi thêm thư mục của shell.

## Impact

- `crates/log_core/src/remote/session.rs`: dùng lại `open_shell` (PTY) với lệnh khởi động của shell riêng.
- `crates/log_nsh/src/device/remote.rs`, `ssh.rs`, `fake.rs`: thêm `Remote::pipe` (mở shell sống lâu) bên cạnh `exec`. FakeRemote có một shell giả đủ để test (cwd, biến, alias, chết, Stop).
- `crates/log_nsh/src/terminal.rs` và một module mới `terminal/session.rs` (hoặc `term_shell.rs`): vòng đời shell theo (Terminal, Device), giao thức đánh dấu đầu/cuối lệnh, Stop, khởi động lại, prompt, Tab.
- `crates/log_nsh/src/commands/engine.rs`: dòng `!` của Terminal đi đường shell riêng; bước shell của Terminal Command giữ `Remote::exec`.
- `crates/log_nsh/tests/terminal.rs`, `terminal_ask_stop.rs`.
- `CONTEXT.md` (mục **Terminal**, và câu phân biệt với **Device Shell**), `openspec/specs/terminal/spec.md`.
- Mỗi (Terminal, Device) giữ thêm một channel SSH khi đã chạy `!`. Không thêm dependency, không cài gì lên Device. ADB chưa có `exec`; khi có, cùng cách này chạy được với `sh` của Android.
