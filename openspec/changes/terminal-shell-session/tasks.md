## 1. Gói dòng `!` và đọc cwd

- [ ] 1.1 Thêm `Step::Typed(String)` trong `commands/engine.rs`, chỉ do nhánh `!` của `steps_on` tạo ra; bước shell của Terminal Command vẫn là `Step::Shell`
- [ ] 1.2 Hàm thuần `wrap(cmd, cwd: Option<&str>, nonce) -> String` tạo chuỗi gói (dòng `cd` chỉ khi có cwd, quote single-quote, lệnh trên dòng riêng, `exit $__s`), kèm unit test cho quote `'`, lệnh có `#` comment và lệnh có `&` cuối
- [ ] 1.3 Nonce ngẫu nhiên tạo một lần mỗi lần chạy app
- [ ] 1.4 Trong `engine::shell`, ở chỗ ghép dòng stdout: nhận và bỏ dòng `__LOG_NSH_CWD_<n>=<PWD>\t<HOME>` (cả `\n` đi trước nó và dòng rỗng nó sinh ra), nhận dòng `__LOG_NSH_GONE_<n>` thành note. Unit test cho output có và không có `\n` cuối
- [ ] 1.5 Thêm `Sink::cwd(&self, device, dir, home)` mặc định không làm gì; `run_steps` gói `Step::Typed` bằng cwd của Device và gọi `sink.cwd` khi có dòng đánh dấu
- [ ] 1.6 Phát hiện shell không POSIX (lỗi parse dòng gói, hoặc exit 0 mà không có dòng đánh dấu): tắt gói cho Device đó trong lần chạy app, ghi note một lần

## 2. State cwd trong Terminal

- [ ] 2.1 Thêm `cwd: Signal<HashMap<String, Cwd>>` vào `Term` (`terminal.rs`); `TermSink::cwd` cập nhật nó, bỏ qua khi run không còn live (`run_gen` đã đổi)
- [ ] 2.2 `run_now` đưa cwd của Device sẽ chạy (`server(w)`, kể cả Device chọn qua "Run on which Device?") vào `run_steps`
- [ ] 2.3 Xác nhận `/clear` không xoá cwd, đóng Log Space thì mất cwd, và `command_label` cùng log của app không chứa chuỗi gói

## 3. Prompt

- [ ] 3.1 Hàm thuần `prompt_dir(dir, home) -> String` (`~`, cắt ở giữa quá khoảng 32 ký tự), kèm unit test
- [ ] 3.2 `prompt_text` ghi `<device> <dir> ›` khi có cwd và online; tooltip của `term-prompt` ghi thư mục đầy đủ

## 4. Tab ở dòng `!`

- [ ] 4.1 Hàm thuần tách dòng: từ cuối, vị trí lệnh hay đối số (sau `|`, `;`, `&&`, `||`, `sudo`, `env`, `time`, `nohup`, `watch`; từ có `/` là đường dẫn), kèm unit test
- [ ] 4.2 Hàm thuần tạo lệnh hỏi đường dẫn (POSIX `for f in <từ>*`, `~/` → `$HOME/`, file ẩn chỉ khi từ bắt đầu bằng `.`, `/` cho thư mục, `head -n 200`) và lệnh hỏi tên lệnh (`compgen -c`, rơi về quét `$PATH`), kèm unit test cho quote
- [ ] 4.3 Hàm thuần áp kết quả: một kết quả (thêm `/` hoặc dấu cách), nhiều kết quả (phần chung dài nhất), escape bằng `\`, kèm unit test
- [ ] 4.4 `complete`: dòng `!` thì chạy lệnh hỏi qua `Remote::exec` trong cwd (thread như `engine::shell`), có `comp_gen`, timeout 2 giây, không làm gì khi offline; dòng `/` giữ như cũ
- [ ] 4.5 Cache tên lệnh theo Device trong lần chạy app
- [ ] 4.6 Danh sách gợi ý dùng lại giao diện `slash_list` (↑↓, Tab/Enter nhận, Esc đóng, gõ tiếp lọc tại chỗ); Enter khi danh sách mở không chạy dòng; có `test_id`
- [ ] 4.7 Cập nhật gợi ý phím và `/help` (Tab ở dòng `!`; Terminal Command không theo thư mục)

## 5. Fake và test

- [ ] 5.1 `device/fake.rs`: FakeRemote hiểu chuỗi gói (cwd, `cd`, thư mục bị xoá, exit status) và trả lời lệnh hỏi đường dẫn và tên lệnh từ cây file giả
- [ ] 5.2 `tests/terminal.rs`: `!cd /var/log` rồi `!pwd`; Stop giữ cwd; thư mục bị xoá; hai Device hai cwd; Terminal Command không theo cwd; exit status giữ nguyên; prompt ghi thư mục
- [ ] 5.3 `tests/terminal.rs`: Tab một kết quả, nhiều kết quả + danh sách, Enter nhận gợi ý, tên lệnh, offline, kết quả về muộn bị bỏ, dòng `/` không đổi
- [ ] 5.4 Chạy `cargo test --test terminal` và `cargo test --test terminal_ask_stop` (chỉ những test này)
- [ ] 5.5 Thử tay trên một Device SSH thật (bash và dash); ghi lại trong design.md nếu có Device fish để thử

## 6. Tài liệu

- [ ] 6.1 Cập nhật mục **Terminal** trong `CONTEXT.md`: thư mục được nhớ giữa các lệnh `!` (chỉ trong bộ nhớ, chỉ cwd), Tab ở dòng `!`, Terminal Command không theo thư mục
- [ ] 6.2 Cập nhật doc comment đầu `terminal.rs`
