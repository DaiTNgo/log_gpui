## Context

Đường chạy hiện tại của một dòng `!` trong Terminal:

```
terminal::run_line ─▶ run_now ─▶ steps_of ─▶ engine::steps_on
   "!cd /var/log"                        └─▶ [Step::Shell("cd /var/log")]
        ─▶ engine::run_steps ─▶ engine::shell (thread) ─▶ Remote::exec
             ─▶ SshRemote::exec ─▶ Session::exec_stream: channel mới, exec, eof
```

Mỗi `Step::Shell` là một channel mới, chạy bằng login shell không interactive, không terminal, stdin đóng. Không state nào sống qua hai lệnh. `engine::shell` cũng là đường chạy bước shell của Terminal Command, cả trong Terminal lẫn trong tab Commands.

`Session::open_shell` (Device Shell) luôn xin PTY. `exec_stream` gửi EOF ngay sau `exec`. Chưa có channel nào vừa không PTY vừa ghi stdin được.

Tab hiện đi vào `terminal::complete`, chỉ khi danh sách `/` đang mở. Danh sách `/` (`slash_list`) đã có chọn ↑↓, Tab, Enter và gợi ý phím.

Các quyết định đã chốt (explore 2026-12-17):
- Terminal phải nhớ **như một shell riêng**: thư mục, biến, `export`, `source`, alias, function.
- Shell **nạp file rc** của user như khi ssh vào.
- **Mất kết nối:** mở shell mới, giữ thư mục, báo state đã mất.
- **Stop:** ngắt tiến trình con trước; nếu sau 2 giây chưa dừng thì giết shell và mở lại ở thư mục cũ.
- Không ghi gì ra file, không giữ qua khi thoát app.

## Goals / Non-Goals

**Goals:**
- Dòng `!` trên một Device chạy trong một shell sống lâu của Terminal cho Device đó, giữ mọi state của shell.
- Exit status, Stop, số dòng lệnh gây ra ("12 new lines"), cách hiện output và cờ "running…" không đổi với người dùng.
- Tab ở dòng `!` hoàn thành đường dẫn và tên lệnh, thấy được alias, function và `PATH` của shell riêng.
- Không cài, không ghi gì lên Device (kể cả file history).

**Non-Goals:**
- Không PTY: không có chương trình toàn màn hình, không có stdin cho lệnh, không có job control (`fg`, `bg`, `⌃Z`). Device Shell lo những thứ đó.
- Không giữ state của shell qua khi shell chết; chỉ thư mục được khôi phục.
- Không phát lại lệnh sau khi khởi động lại.
- Không hoàn thành theo ngữ cảnh lệnh (branch của `git checkout`, option `--…`).
- Terminal Command không chạy trong shell riêng.
- Không hỗ trợ shell riêng cho fish và csh.

## Decisions

### 1. Một channel không PTY, stdin mở, cho mỗi (Terminal, Device) — thay bằng Decision 10

```
Term (một Live Log Space)
 ├─ prod-1 ─▶ ShellSession { channel, pid, cwd, home, state }
 └─ prod-2 ─▶ (chưa mở: dòng `!` đầu tiên trên prod-2 sẽ mở)
```

- `log_core::remote::Session` có thêm `open_pipe(command) -> (PipeOut, PipeIn)`: `channel_open_session` + `exec`, không `request_pty`, không gửi EOF; `PipeOut` tách stdout và stderr (extended data).
- `Remote` có thêm `pipe(&self, d, command) -> Result<Pipe, String>`, mặc định là "cannot run commands", được SshRemote và FakeRemote cài.
- Shell được mở khi chạy dòng `!` đầu tiên trên Device đó (không mở sẵn khi Terminal hiện, để Log Space không chạy `!` thì không tốn channel), và đóng (EOF rồi close channel) khi Log Space bị đóng hoặc app thoát.
- Không PTY vì có PTY thì output trộn stdout/stderr, có echo, có prompt, phải giả lập terminal và đoán prompt. Không PTY thì chỉ cần giao thức đánh dấu (Decision 3).

Phương án đã loại: chỉ nhớ cwd bằng cách gói mỗi lệnh (không giữ được biến, alias, venv; đây là bản đầu của change này); PTY ẩn (giống Device Shell thứ hai, phải đoán prompt).

### 2. Khởi động: shell interactive, nạp rc, rồi im lặng

`pipe` chạy một lệnh duy nhất, viết sao cho login shell nào cũng chạy được (kể cả fish và csh: chỉ có `exec`, một chuỗi trong nháy đơn, không có `!`):

```sh
exec /bin/sh -c 'S=${SHELL:-/bin/sh}; case "${S##*/}" in bash) exec "$S" --noediting -il;; zsh|sh|dash|ksh|mksh|ash) exec "$S" -il;; *) echo "LNS-UNSUPPORTED ${S##*/}"; exit 97;; esac'
```

| `$SHELL` | lệnh mở | rc được nạp |
|---|---|---|
| bash | `bash --noediting -il` | `.bash_profile`/`.profile`, và `.bashrc` (interactive) |
| zsh | `zsh -il` | `.zprofile`, `.zshrc`, `.zlogin` |
| sh, dash, ksh, mksh, ash | `$SHELL -il` | `.profile`, `$ENV` |
| fish, csh, tcsh, khác | in `LNS-UNSUPPORTED <tên>`, exit 97 | (xem Decision 8) |

`-i` không có tty sẽ in prompt và vài cảnh báo ("can't access tty; job control turned off") ra stderr. Ngay sau khi mở, app ghi vào stdin một khối khởi tạo:

```sh
set +m 2>/dev/null; unset HISTFILE; HISTSIZE=0; SAVEHIST=0     # không job control, không ghi history trên Device
PS1=; PS2=; PS4=; PROMPT_COMMAND=; RPROMPT=
# chỉ zsh: precmd_functions=(); preexec_functions=(); unsetopt zle prompt_sp prompt_cr; PROMPT_EOL_MARK=
__lnsb_<n>() { eval "$1"; }
__lns_<n>() { __lnsb_<n> "$1" </dev/null; __s=$?; printf '\n\036LNS<n>E %s %s\t%s\n' "$__s" "$PWD" "$HOME"; printf '\036LNS<n>X\n' >&2; return $__s; }
cd -- '<cwd>' 2>/dev/null                        # chỉ khi khởi động lại
printf '\036LNS<n>R %s\n' "$$"; printf '\036LNS<n>X\n' >&2
```

Kết quả spike (2026-12-17, chạy local qua pipe không tty, tương đương `ssh -T`; bash 3.2, zsh 5.9 có oh-my-zsh, dash 0.5):
- `cd`, `export`, alias và function gõ ở lệnh trước đều có ở lệnh sau qua `eval`, trên cả ba shell. `return 3` vẫn in dòng `E` với status 3. `cat` nhận EOF ngay. Quote nháy đơn đúng với `'` và `"` lồng nhau.
- bash `-i` không tty vẫn dùng readline và **echo lại dòng nhận được ra stderr**: phải mở bằng `--noediting`.
- zsh in dấu PROMPT_SP (`%  \r \r`) ra stderr trước mỗi lệnh, lọt vào cửa sổ lệnh: phải `unsetopt prompt_sp prompt_cr` và `PROMPT_EOL_MARK=`.
- Sau các chỉnh đó, stderr trong cửa sổ lệnh chỉ còn stderr thật của lệnh, trên cả ba shell. Banner và prompt của rc (Apple notice, theme oh-my-zsh) đều nằm trước dòng `R`.
- `printf abc` cho `abc\n\036…E`: đúng một `\n` trước dòng `E` là của giao thức và phải bỏ.
- Stop: `pkill -INT -P <pid>` dừng `tail -f /dev/null | cat` với status 130 trên cả ba shell, và state còn nguyên. bash 3.2 in thêm `tcsetattr: Inappropriate ioctl for device` ra stderr, nhưng output sau Stop không vào console nên không thấy. Vòng `while true; do :; done` không dừng sau 2 giây trên cả ba: đúng là phải rơi vào nhánh giết shell.
- Chưa thử trên Device SSH thật (task 7.6).

- Mọi thứ trước dòng `R` (output của rc, banner, cảnh báo) bị bỏ. Riêng nó ghi vào log của app ở mức debug, để còn tìm lỗi.
- `$$` là pid của shell, dùng cho Stop.
- Không có dòng `R` trong 10 giây (rc treo hoặc hỏi gì đó): đóng channel, chạy dòng `!` đó theo cách cũ, và console ghi "The shell on prod-2 did not start (its rc file may be waiting for input); this command ran on its own". Lần `!` sau thử mở lại.
- `<n>` là nonce ngẫu nhiên tạo mỗi lần chạy app; `\036` (RS) làm dòng đánh dấu không thể trùng output thường.

### 3. Giao thức của một lệnh

Dòng `!cmd` được ghi vào stdin thành:

```sh
__lns_<n> '<cmd, quote single-quote>'
```

- `eval` trong một function của chính shell, nên `cd`, `export`, `source`, `alias`, function, `set` đều tác động lên shell và còn ở lệnh sau. Alias định nghĩa ở lệnh trước được dùng ở lệnh sau, vì shell interactive bật mở rộng alias và `eval` parse lúc chạy.
- `</dev/null`: lệnh không đọc được các dòng giao thức sau; `cat` hay `read` nhận EOF, như `!` hiện nay.
- Lệnh kết thúc khi đã nhận **cả** dòng `E` trên stdout lẫn dòng `X` trên stderr, nên phần stderr đến muộn vẫn thuộc đúng lệnh. Dòng `E` cho exit status, thư mục và `$HOME`.
- `\n` mà `printf` thêm trước dòng `E` thuộc về dòng đánh dấu. Nếu output đã kết thúc bằng xuống dòng thì dòng rỗng do nó sinh ra cũng bị bỏ.
- Output ngoài cửa sổ một lệnh (ví dụ một prompt hay job notification rc cài) bị bỏ.
- Mỗi shell chạy một lệnh mỗi lúc. Terminal đã khoá bằng `busy`; "Run on which Device?" và lệnh hỏi xác nhận đi trước khi ghi vào shell.
- Lệnh gọi `exit` hoặc `exec`, hoặc tự kill shell: channel đóng mà không có `E`. Lệnh được coi là kết thúc không có exit status, và shell được coi là đã chết (Decision 5).
- `return` ở cấp ngoài của `cmd` sẽ thoát khỏi function sớm và bỏ qua dòng `E`. Vì vậy `eval` nằm trong một function con riêng, `__lnsb_<n>() { eval "$1"; }`, và `__lns_<n>` gọi `__lnsb_<n> "$1" </dev/null`. `return` chỉ thoát function con, còn dòng `E` vẫn được in.

### 4. Stop — thay bằng Decision 10

```
Stop ─▶ exec riêng: pkill -INT -P <pid>   (không có pkill: kill -INT các pid từ `ps -o pid= --ppid <pid>`)
        │
        ├─ dòng E về trong 2 s ─▶ xong (exit status 130…), shell giữ nguyên
        └─ chưa về sau 2 s ───▶ kill -KILL <pid>, đóng channel
                                ─▶ shell coi là chết (Decision 5), "running…" tắt ngay
```

- Ngắt tiến trình con thì shell interactive không chết và chạy tiếp tới dòng `E`.
- Lệnh chạy ngay trong shell (vòng `while`, `sleep` trong `$(…)` ở một số shell) không có tiến trình con để ngắt, nên rơi vào nhánh giết shell.
- `run_gen` giữ nguyên ý nghĩa hiện tại: output về sau khi Stop không vào console.

### 5. Shell chết và khởi động lại

`ShellSession.state`: `Starting → Ready ⇄ Running → Dead`.
- Vào `Dead` khi channel đóng (mất kết nối, `exit`, Stop giết shell) hoặc khi Device bị ngắt kết nối.
- Dòng `!` kế tiếp trên Device đó mở shell mới (Decision 2) với `cd` về thư mục cuối cùng đã biết. Trước output của lệnh, console ghi một dòng note: "Shell restarted on prod-2; variables and aliases were lost". Nếu thư mục cũ không còn: "… ; /tmp/x no longer exists, started in the login folder".
- Không phát lại lệnh nào.
- Mất kết nối khi đang chạy một lệnh: lệnh kết thúc không có exit status như hiện nay, shell chuyển `Dead`.

### 6. Prompt

`prompt_text` ghi `<device> <dir> ›` khi đã có thư mục (từ dòng `E`) và Device online. `<dir>` dùng `~` thay `$HOME`, cắt ở giữa khi quá khoảng 32 ký tự (như `prompt_name`), và đầy đủ trong tooltip. Chưa chạy `!` nào trên Device đó thì vẫn là `prod-2 ›`. Offline thì tên mờ, nhưng chữ của prompt (cả thư mục) giữ nguyên, để ô nhập không xê dịch (quy tắc đã có của Terminal). Thư mục còn được nhớ sau khi shell chết, để khôi phục và để prompt vẫn đúng.

### 7. Tab ở dòng `!`

```
q = "!tail -f /var/lo"  ─Tab─▶  từ cuối = "/var/lo", vị trí = đối số
     │
     ├─ shell riêng Ready: hỏi trong chính nó (thấy alias, function, PATH, thư mục)
     ├─ shell đang chạy lệnh / chưa mở: exec riêng, trong thư mục đã nhớ
     │     (tên lệnh: dùng danh sách cache của lần hỏi trước, nếu có)
     ▼
     0 kết quả: không đổi · 1: điền (thư mục "/", khác " ") · nhiều: phần chung + danh sách
```

- **Từ cuối:** phần sau dấu cách cuối cùng không bị escape. Caret được coi là ở cuối dòng.
- **Vị trí lệnh:** từ đầu tiên sau `!`, sau `|`, `;`, `&&`, `||`, và sau `sudo`, `env`, `time`, `nohup`, `watch`. Từ có `/` luôn là đường dẫn.
- **Hỏi trong shell riêng:** một function `__lnsc_<n>` được định nghĩa cùng khối khởi tạo, chạy theo cùng giao thức đánh dấu (không đổi thư mục hay biến của shell). Đường dẫn: POSIX `for f in <từ>*`, `~/` → `$HOME/`, file ẩn chỉ khi từ bắt đầu bằng `.`, `/` cho thư mục, tối đa 200. Tên lệnh: bash `compgen -c -A function -a`, zsh `print -l ${(k)commands} ${(k)aliases} ${(k)functions} ${(k)builtins}`, shell khác quét `$PATH`. Lọc theo tiền tố, tối đa 200.
- **Điền vào:** tên có dấu cách hoặc ký tự đặc biệt của shell được escape bằng `\`.
- **Danh sách gợi ý:** dùng lại giao diện `slash_list` (↑↓ chọn, Tab/Enter nhận, Esc đóng, gõ tiếp thì lọc tại chỗ). Enter khi danh sách đang mở nhận gợi ý chứ không chạy dòng.
- **Bất đồng bộ:** mỗi lần Tab tăng `comp_gen`; kết quả về muộn bị bỏ; quá 2 giây thì bỏ, không báo. Offline thì không làm gì. Tab không làm shell chạy `Starting` (không mở shell chỉ để hoàn thành).
- Tab không rời ô nhập ở dòng `!`, như ở dòng `/`.

### 8. Shell không POSIX

Nếu `$SHELL` là fish, csh, tcsh hoặc không nhận ra, hoặc khối khởi tạo báo lỗi cú pháp: Device đó không có shell riêng trong lần chạy app này. Mỗi dòng `!` chạy theo cách cũ (`Remote::exec`) và console ghi một lần: "prod-2's shell (fish) is not supported; each command runs on its own and nothing is kept". Tab chỉ hoàn thành đường dẫn qua exec riêng, bắt đầu từ thư mục đăng nhập.

### 9. Terminal Command không vào shell riêng

`steps_on` tạo `Step::Typed(String)` cho dòng `!`, và giữ `Step::Shell` cho bước của Terminal Command. `run_steps` đưa `Step::Typed` sang shell riêng qua `Sink` (chỉ `TermSink` có shell; tab Commands và MCP không tạo `Step::Typed`). `/launch`, `/tail-api`… chạy như hiện nay ở thư mục đăng nhập, không thấy biến hay alias user đã gõ: một script viết một lần cho mọi Device (rule 52) không được phụ thuộc state của một phiên gõ tay.

### 10. Chạy trên PTY (bản sau, 2026-12-17)

Người dùng muốn shell của Terminal giống Device Shell hơn, nhưng vẫn giữ console dạng dòng (đếm dòng log, Terminal Command, Save as command). Shell riêng chuyển sang channel **có PTY** (`Session::open_shell(cols, rows, Some(LAUNCH))`, 200×50, `TERM=xterm-256color`). Thay cho Decision 1, phần stdin của Decision 3 và Decision 4:

- **Một luồng output:** stdout, stderr, echo của terminal và prompt đi chung. Dòng `X` trên stderr bỏ đi; output không còn tô stderr riêng.
- **Prompt là dấu đánh dấu:** dòng cuối khối khởi tạo đặt `PS1` thành `\n\036LNS<n>P\n` (chữ cố định, không cần shell mở rộng biến trong prompt, nên dash cũ cũng được). Mỗi khi shell trở về chờ lệnh, nó in dấu `P`. Một lệnh xong khi đã có `E` rồi `P`. Shell sẵn sàng khi đã có `R` rồi `P`.
- **Echo:** terminal của Device in lại dòng app gửi. Dòng đầu tiên sau khi gửi, nếu đúng bằng dòng đã gửi, bị bỏ. Dòng người dùng gõ cho lệnh đang chạy được terminal in lại như trong shell thật; chương trình tắt echo (`sudo`, `read -s`) thì không. App không tự in lại dòng nào, và dòng gửi cho lệnh không vào lịch sử ↑↓.
- **Input khi lệnh chạy:** `__lns_<n>` không còn `</dev/null`. Trong lúc một dòng `!` chạy, Enter gửi dòng trong ô nhập (kèm `\n`) vào shell (`term_shell::input`). Shell rảnh thì app không gửi gì ngoài dòng giao thức.
- **Stop = ⌃C thật:** app gửi byte `\x03`. Terminal gửi SIGINT cho nhóm tiến trình đang chạy; shell interactive bỏ cả function đang chạy và in dấu `P` mà không có `E`. Khi đó app gửi `__lnse_<n>`, function này in `E` với `$?` và thư mục hiện tại, để thư mục vẫn đúng. Vòng `while` trong shell cũng dừng, nên state còn nguyên. Sau 2 giây chưa có `P` (chương trình bỏ qua ⌃C) thì vẫn `kill -KILL <pid>` và đóng channel như trước. `pkill -INT -P` không còn dùng.
- **`\r`:** dòng kết thúc bằng `\r\n` bỏ `\r`. `\r` giữa dòng (thanh tiến độ) chỉ giữ phần sau `\r` cuối cùng.
- **Pager:** khối khởi tạo đặt `PAGER=cat GIT_PAGER=cat SYSTEMD_PAGER=cat MANPAGER=cat`.
- **Độ dài dòng:** terminal ở chế độ canonical giới hạn một dòng input khoảng 4095 byte trên Linux (1023 trên macOS). Mỗi dòng của khối khởi tạo ngắn hơn 1000 byte. Một dòng `!` dài hơn 4000 byte sau khi quote thì chạy riêng (`engine::shell`), console ghi lý do.
- **Code bị bỏ:** `Session::open_pipe`, `PipeOutput` và dòng `X` không còn dùng thì xoá. `Remote::pipe` giữ tên nhưng mở PTY.

Spike (python `pty`, máy local) trên bash 3.2 `--noediting -il`, zsh 5.9 `-il` có oh-my-zsh và dash `-il`:
- `cd`, `export`, alias được giữ;
- `[ -t 0 ]` và `[ -t 1 ]` đúng;
- `read x` nhận dòng gõ khi lệnh đang chạy, và terminal in lại dòng đó;
- ⌃C dừng `sleep 30` và cả `while true; do :; done`: chỉ có `P` mà không có `E`, sau đó `__lnse` trả `E` (130 trên zsh và dash, 1 trên bash 3.2) và đúng thư mục; state còn nguyên;
- echo của dòng gửi luôn là dòng đầu tiên;
- zsh bật zle khi có tty, nhưng `unsetopt zle` trong khối khởi tạo đủ để các dòng sau không bị zle xử lý.

### 11. Ô nhập nhiều dòng (2026-12-17)

Người dùng xác nhận UX: Terminal không phải màn hình terminal mà là một ô nhập app tự làm để có tính năng riêng (`/`, Tab, đếm dòng log…), và `!` chạy trong shell riêng (không dùng chung Device Shell). Ô nhập đổi sang nhiều dòng:

- `input().multiline(true)` với `SubmitBehavior::Submit`: nsh cho Enter gửi và Shift+Enter xuống dòng (đã có sẵn trong nsh, ví dụ `return_key` trên macOS). Ô tự cao theo nội dung, tối đa 8 dòng (`max_h`).
- ↑↓ chỉ là lịch sử khi ô có một dòng hoặc một danh sách đang mở; ô nhiều dòng để ↑↓ cho con trỏ.
- Khối `!` nhiều dòng được quote nguyên khối trong `__lns_<n> '…'`: chuỗi trong dấu nháy đơn trải nhiều dòng, shell đọc tiếp (PS2 rỗng nên không in gì), rồi `eval` cả khối. Terminal in lại từng dòng gửi đi, nên `Reader` bỏ lần lượt các dòng echo khớp với các dòng đã gửi. Giới hạn 4000 byte tính trên từng dòng.
- Dòng `/` nhiều dòng bị từ chối (Terminal Command có một dòng tham số).
- Danh sách `/` và danh sách Tab mở phía trên ô nhập, cách đáy theo số dòng của ô.

## Risks / Trade-offs

- **rc in ra hoặc đổi hành vi** (oh-my-zsh, powerlevel10k, `set -e` trong rc, `exec tmux`): output khởi động đã bị bỏ; `exec tmux` không tty sẽ lỗi và rơi vào timeout khởi động (Decision 2). Cần thử trên một Device có oh-my-zsh.
- **`set -e` / `set -u` user gõ:** `set -e` làm shell chết khi một lệnh sau thất bại. Shell sẽ khởi động lại và báo. Chấp nhận, vì đó đúng là hành vi của shell.
- **Một channel mỗi (Terminal, Device):** OpenSSH mặc định `MaxSessions 10` mỗi kết nối, và các Live follow cũng dùng channel. Nếu mở channel bị từ chối, Terminal chạy lệnh theo cách cũ và báo "prod-2 refused another session; this command ran on its own".
- **Lệnh đọc stdin (bản PTY):** `cat` không có đối số sẽ chờ input như trong shell thật; người dùng gõ cho nó hoặc nhấn Stop. Mật khẩu `sudo` hiện rõ trong ô nhập cho tới khi nhấn Enter (terminal không in lại nó vào console). Ô nhập không tự che chữ.
- **Chương trình toàn màn hình (bản PTY):** `top`, `vim` chạy được nhưng chỉ in mã điều khiển vào console; người dùng nhấn Stop. `/help` nói dùng Device Shell.
- **Lệnh chạy nền (`cmd &`):** shell interactive in job notification ngoài cửa sổ lệnh, bị bỏ. Output của job nền in ra sau khi lệnh kết thúc cũng bị bỏ cho tới lệnh kế tiếp, lúc đó nó lẫn vào output của lệnh kế. Ghi vào `/help`: dùng Device Shell cho job nền.
- **Shell chết làm mất state:** chỉ thư mục được khôi phục. Note trên console nói rõ.
- **Stop giết shell:** có thể bất ngờ khi người dùng đã `source` nhiều thứ. Với PTY, chỉ xảy ra khi chương trình bỏ qua ⌃C quá 2 giây.

## Open Questions

- Dòng kết quả có ghi thư mục ("ran on prod-2 in /var/log · …") không, hay chỉ prompt là đủ?
- Decision 3: kiểm thử function con `__lnsb_<n>` (cho `return`) và việc alias được mở rộng trong `eval` trên bash, zsh và dash trước khi chốt.
