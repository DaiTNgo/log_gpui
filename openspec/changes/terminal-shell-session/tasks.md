## 1. Spike: giao thức trên shell thật

- [x] 1.1 Trên bash, zsh (có và không có oh-my-zsh) và dash, chạy tay `ssh -T host 'exec $SHELL -il'` rồi gõ khối khởi tạo của design (Decision 2): xác nhận dòng `R` về, prompt và cảnh báo chỉ ra stderr, `HISTFILE` không bị ghi
- [x] 1.2 Kiểm thử `__lns_<n>`: `cd`, `export`, `source`, alias gõ ở lệnh trước dùng được ở lệnh sau qua `eval`, `return` ở cấp ngoài vẫn in dòng `E`, `cat` nhận EOF, exit status đúng
- [x] 1.3 Kiểm thử Stop: `pkill -INT -P <pid>` với `tail -f`, với pipeline, và với vòng `while` (phải rơi vào nhánh giết shell)
- [x] 1.4 Ghi kết quả và chỗ phải sửa vào design.md (Decision 2, 3, 4)

## 2. Channel không PTY, stdin mở

- [x] 2.1 `log_core::remote::Session::open_pipe(command) -> (PipeOut, PipeIn)`: exec không `request_pty`, không gửi EOF, stdout và stderr tách riêng
- [x] 2.2 `Remote::pipe(&self, d, command) -> Result<Pipe, String>` mặc định "cannot run commands"; cài cho `SshRemote`
- [x] 2.3 `FakeRemote::pipe`: một shell giả hiểu khối khởi tạo và giao thức (`cd`, `export`, `alias`, `exit`, lệnh dài để Stop, vòng lặp không ngắt được, rc in ra lúc khởi động, rc treo, shell fish)

## 3. Phiên shell riêng

- [x] 3.1 Module mới (`terminal/session.rs` hoặc `term_shell.rs`): `ShellSession { state, pid, cwd, home, … }` với `Starting → Ready ⇄ Running → Dead`; `Term` giữ `HashMap<device, ShellSession>`
- [x] 3.2 Nhận ra loại shell qua `$SHELL` (exec ngắn), chọn lệnh mở theo bảng ở Decision 2; fish/csh/khác thì đánh dấu không hỗ trợ cho Device đó trong lần chạy app
- [x] 3.3 Khởi động: ghi khối khởi tạo (nonce mỗi lần chạy app, `cd` khi khởi động lại), bỏ mọi output trước dòng `R` (log debug), timeout 10 giây
- [x] 3.4 Hàm thuần quote single-quote cho lệnh, và bộ đọc dòng đánh dấu `E`/`X`/`R` trên hai luồng (bỏ `\n` trước `E` và dòng rỗng nó sinh ra; output ngoài cửa sổ lệnh bị bỏ), kèm unit test cho output có và không có `\n` cuối, stderr về sau stdout
- [x] 3.5 Chạy một lệnh: ghi `__lns_<n> '<cmd>'`, chuyển output vào `TermSink` như `engine::shell` đang làm, kết thúc khi có cả `E` và `X`, cập nhật `cwd`/`home`
- [x] 3.6 Shell chết (channel đóng, Device ngắt kết nối): chuyển `Dead`; dòng `!` kế tiếp mở lại ở thư mục cũ và ghi note "Shell restarted on …" (kèm câu thư mục không còn khi cần)
- [x] 3.7 Các đường rơi về chạy riêng (`Remote::exec`) kèm note: shell không hỗ trợ, không khởi động xong, Device từ chối session
- [x] 3.8 Đóng channel khi Log Space bị đóng và khi app thoát

## 4. Nối vào Terminal

- [x] 4.1 `Step::Typed(String)` trong `commands/engine.rs`, chỉ do nhánh `!` của `steps_on` tạo; `run_steps` đưa nó sang shell riêng qua `Sink` (hàm mặc định trả "không có shell", chỉ `TermSink` cài). Bước của Terminal Command giữ `Step::Shell` và `Remote::exec`
- [x] 4.2 `run_now` dùng shell của Device sẽ chạy (`server(w)`, kể cả Device chọn qua "Run on which Device?")
- [x] 4.3 Stop: `pkill -INT -P <pid>` qua exec riêng (rơi về `ps --ppid` khi không có `pkill`), chờ 2 giây, rồi `kill -KILL <pid>` và đóng channel; prompt trở lại ngay; giữ ý nghĩa `run_gen`
- [x] 4.4 Xác nhận `command_label`, log của app và Search History không chứa lệnh hay khối khởi tạo; `/clear` không đụng shell

## 5. Prompt

- [x] 5.1 Hàm thuần `prompt_dir(dir, home)` (`~`, cắt ở giữa quá khoảng 32 ký tự), kèm unit test
- [x] 5.2 `prompt_text` ghi `<device> <dir> ›` khi có thư mục và online (kể cả sau khi shell chết); tooltip của `term-prompt` ghi đầy đủ

## 6. Tab ở dòng `!`

- [x] 6.1 Hàm thuần tách dòng: từ cuối, vị trí lệnh hay đối số, kèm unit test
- [x] 6.2 `__lnsc_<n>` trong khối khởi tạo (đường dẫn POSIX glob; tên lệnh theo loại shell), chạy theo giao thức đánh dấu, không đổi state
- [x] 6.3 Đường hỏi riêng qua `Remote::exec` khi shell đang chạy lệnh hoặc chưa mở, trong thư mục đã nhớ; cache tên lệnh theo Device
- [x] 6.4 Hàm thuần áp kết quả (một kết quả, phần chung dài nhất, escape `\`), kèm unit test
- [x] 6.5 `complete`: dòng `!` đi đường mới với `comp_gen`, timeout 2 giây, không làm gì khi offline; dòng `/` giữ nguyên
- [x] 6.6 Danh sách gợi ý dùng lại giao diện `slash_list`; Enter khi danh sách mở không chạy dòng; có `test_id`

## 7. Test

- [x] 7.1 `tests/terminal_shell.rs` (binary riêng): cd, export, alias gõ tay, alias từ rc, `cat` nhận EOF, hai Device hai shell, exit status, Terminal Command không thấy state, output rc không vào console
- [x] 7.2 `tests/terminal_shell.rs`: shell chết (mất kết nối, `!exit`) rồi mở lại ở thư mục cũ kèm note; thư mục cũ đã bị xoá; shell fish rơi về chạy riêng; rc treo rơi về chạy riêng
- [x] 7.3 `tests/terminal_shell.rs`: Stop giữ shell khi tiến trình con dừng; Stop giết shell khi vòng lặp không dừng sau 2 giây
- [x] 7.4 `tests/terminal_shell.rs`: prompt ghi thư mục; Tab một kết quả, nhiều kết quả + danh sách, Enter nhận gợi ý, alias của shell riêng, offline, kết quả về muộn bị bỏ, dòng `/` không đổi
  - Chưa có test giao diện cho: alias từ file rc (fake không có rc; bản chạy shell thật trong `term_shell::tests::real_shells_speak_the_protocol` chạy không rc), hai Device hai shell, và rc treo (chờ 10 giây). Đường rơi về chạy riêng chỉ được test với shell fish.
- [x] 7.5 Chạy `cargo test --test terminal` và `cargo test --test terminal_ask_stop` (chỉ những test này)
- [ ] 7.6 Thử tay trên Device SSH thật: bash, zsh có oh-my-zsh, dash

## 8. Tài liệu

- [x] 8.1 Cập nhật mục **Terminal** trong `CONTEXT.md`: mỗi Device một shell riêng của Terminal (nạp rc, stdin đóng, không PTY, sống tới khi đóng Log Space, khởi động lại giữ thư mục), Stop, Tab ở dòng `!`, Terminal Command không vào shell riêng; sửa câu _Avoid_ của **Device Shell** cho rõ khác biệt
- [x] 8.2 Cập nhật doc comment đầu `terminal.rs` và `/help` (job nền và chương trình toàn màn hình: dùng Device Shell)

## 9. Bản PTY (Decision 10)

- [x] 9.1 Spike giao thức PTY trên bash, zsh có oh-my-zsh, dash (máy local): dấu `P`, echo, input khi chạy, ⌃C cả `sleep` lẫn vòng `while`
- [x] 9.2 `SshRemote::pipe` mở `open_shell(200, 50, Some(LAUNCH))`; xoá `Session::open_pipe` và `PipeOutput`
- [x] 9.3 `term_shell`: khối khởi tạo (pager, PS1 là dấu `P`, `__lnse_<n>`, bỏ `</dev/null` và dấu `X`); `Reader` một luồng (bỏ echo, `\r`, chờ `E` rồi `P`); dòng quá 4000 byte chạy riêng
- [x] 9.4 Stop gửi `\x03`; có `P` mà thiếu `E` thì gửi `__lnse_<n>`; 2 giây chưa có `P` thì giết shell; xoá `stop_command`
- [x] 9.5 `term_shell::input` và Terminal: Enter khi một dòng `!` đang chạy gửi dòng vào shell, không vào lịch sử ↑↓, không tự in lại; placeholder của ô nhập nói điều đó
- [x] 9.6 Fake shell nói giao thức PTY (echo, dấu `P`, ⌃C, `read`, chương trình bỏ qua ⌃C); unit test `real_shells_speak_the_protocol` chạy qua PTY
- [x] 9.7 Sửa `tests/terminal_shell.rs` theo spec mới (lệnh hỏi lại, input không vào lịch sử, Stop vòng lặp giữ shell, Stop chương trình bỏ qua ⌃C mở lại shell); chạy `terminal_shell`, `terminal`, `terminal_ask_stop`, `commands`
- [x] 9.8 Cập nhật `CONTEXT.md`, doc comment `term_shell.rs`/`terminal.rs` và `/help`

## 10. Ô nhập nhiều dòng (Decision 11)

- [x] 10.1 Ô nhập `multiline` (Enter gửi, Shift+Enter xuống dòng), tối đa 8 dòng; danh sách `/` và Tab mở trên ô theo số dòng
- [x] 10.2 ↑↓ là lịch sử chỉ khi ô một dòng hoặc danh sách đang mở; khối nhiều dòng vào lịch sử nguyên khối
- [x] 10.3 Khối `!` nhiều dòng chạy nguyên khối trong shell riêng; `Reader` bỏ echo của mọi dòng đã gửi; giới hạn độ dài theo từng dòng; unit test với shell thật
- [x] 10.4 Dòng `/` nhiều dòng bị từ chối kèm lý do; input nhiều dòng cho lệnh đang chạy gửi từng dòng
- [x] 10.5 Test giao diện (Shift+Enter, chạy khối, `/` nhiều dòng, lịch sử) và cập nhật `CONTEXT.md`, doc comment, `/help`

