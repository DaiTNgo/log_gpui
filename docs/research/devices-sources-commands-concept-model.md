# Devices, Sources và Commands: các công cụ khác mô hình hoá "nơi chốn", "luồng log" và "hành động" như thế nào

## Question

log_nsh có ba vùng trên cùng: **Log Space** (canvas các dòng log, Static hoặc Live), **Devices** (kết nối đã lưu, mỗi cái đúng một Connection Type: SSH, ADB, Serial, Telnet, Browser) và **Commands** (Terminal Command, Command Set gửi tới một Device). Nhu cầu mới liên tục xuất hiện: follow file log trên máy này, follow output của lệnh, Browser Console, sau này có VNC viewer. Hiện "máy này" không phải là Device. Vì vậy mới có các cặp bất đối xứng Local Command/Remote Command và Local Live File/Remote File, còn VNC thì chưa có chỗ.

Có hai cách định nghĩa lại đang được cân nhắc. Ghi chú này đánh giá chúng chứ không mặc định xác nhận:

- **Ứng viên A (per-host + capabilities):** Device là một *nơi chốn* có *năng lực* (Files, Shell, Sources, Screen/VNC, Run). "This Computer" là một Device dựng sẵn. Log Space đọc Sources (file, output lệnh, Logcat, serial, browser tab) bất kể chúng ở đâu. Commands là hành động gửi tới một Device, tách khỏi Sources (Follow khác Run).
- **Ứng viên B (per-protocol session, kiểu MobaXterm):** mỗi cặp (connection type, host) là một Session đã lưu, mọi type ngang hàng nhau (SSH, VNC, RDP, Serial, Shell, Browser…), còn terminal cục bộ là một nút trên toolbar.

Với mỗi công cụ, ghi chú trả lời sáu câu:

- (a) Danh từ cấp cao nhất trong UI và nghĩa của từng cái.
- (b) Máy cục bộ ngang hàng với đích từ xa hay là trường hợp đặc biệt.
- (c) Mục đã lưu theo host (kèm năng lực) hay theo giao thức.
- (d) Log/stream nằm ở đâu, phiên tương tác (shell, màn hình) nằm ở đâu.
- (e) Macro/snippet nằm ở đâu và nhắm vào cái gì.
- (f) Phàn nàn của người dùng hoặc ghi chú thiết kế có tài liệu về lựa chọn đó.

Quy ước:

- Mọi nguồn được đọc ngày 2026-12-15. Mỗi khẳng định có link và mục (section) của nguồn. Khi trang không có heading rõ, tôi ghi tên mục gần nhất hoặc tên trang.
- **[Suy luận]** đánh dấu điều tôi suy ra, không phải nguồn nói.
- **[Không đọc được]** đánh dấu nguồn tôi không đọc được toàn văn. Khi đó tôi không dùng nội dung của nó để kết luận.
- Thuật ngữ viết hoa như Device, Connection Type, Live Log Space, Local Command, Remote Command, Device Shell, Terminal, Terminal Command, Command Set, Browser Console, Device Files, Connect lấy từ `CONTEXT.md`.
- Phần lớn nguồn là tài liệu chính thức của nhà phát hành. Tài liệu chỉ mô tả cách dùng nên hiếm khi nói *vì sao* chọn mô hình đó. Phần (f) vì thế mỏng. Chỗ nào tôi không tìm thấy phàn nàn hay ghi chú thiết kế, tôi ghi rõ là không tìm thấy.
- Tôi đã đọc tài liệu Lens thay cho Headlamp. Trang chủ tài liệu Headlamp không có nội dung về logs, exec hay port-forward, nên tôi không dùng Headlamp. Tôi không đọc Grafana Explore và Microsoft Remote Desktop. Ba công cụ thêm là Chrome `chrome://inspect`, lnav và Windows Terminal profiles.
- Ghi chú liền kề: `docs/research/log-debugging-user-behavior.md`, nói về thói quen debug bằng log.

## TL;DR

Xếp theo mức liên quan tới quyết định. Thứ hạng là **[Suy luận]** từ bằng chứng bên dưới.

1. **Khi một máy có nhiều đường vào, công cụ dần đi theo hướng "nơi chốn trước, giao thức sau".** Các công cụ sinh ra theo kiểu per-protocol đều phải thêm cầu nối:
   - Termius định nghĩa Host là một máy "accessed via multiple protocols" ([glossary](https://docs.termius.com/getting-started/glossary)).
   - Devolutions RDM thêm *host linking*: một Host entry phục vụ nhiều kết nối RDP/SSH/PowerShell để khỏi lặp cấu hình và credential ([Host linking](https://docs.devolutions.net/rdm/concepts/intermediate-concepts/host-linking-host-management)).
   - Royal TS có "Connect using Template", dựng kết nối kiểu khác từ một kết nối có sẵn ([Working with Templates](https://docs.royalapps.com/r2023/royalts/tutorials/working-with-templates.html)).
   - MobaXterm thêm shared credentials (8.0) và mục chuột phải "open an SFTP session with the same parameters" trên session SSH (26.4) ([changelog](https://mobaxterm-en.mobatek.net/download-home-edition.html)).
   
   Đây là bằng chứng mạnh nhất cho ứng viên A, và cũng là chi phí thật của ứng viên B.
2. **Analogue gần nhất với log_nsh là Android Studio: tổ chức theo chức năng, thiết bị là tham số.** Logcat, Device Explorer và Running Devices (mirror màn hình) là ba tool window riêng, mỗi cái có ô chọn thiết bị riêng. Mỗi split của Logcat có thiết bị riêng. Device Manager quản lý thiết bị và bật/tắt mirroring ([Logcat "Use Logcat in multiple windows"](https://developer.android.com/studio/debug/logcat), [Device Explorer](https://developer.android.com/studio/debug/device-file-explorer), [Run on a device "Device mirroring"](https://developer.android.com/studio/run/device)). Tương ứng với log_nsh: Log Space ≈ Logcat, Device tab ≈ Device Explorer + Running Devices, "Screen" ≈ Running Devices.
3. **Máy cục bộ được đối xử ngang hàng trong công cụ *xem*, và là trường hợp đặc biệt trong công cụ *terminal*.**
   - Ngang hàng: Console.app đặt "your Mac" chung danh sách Devices với iPhone/iPad ([Log messages](https://support.apple.com/guide/console/log-messages-cnsl1012/mac)). Lens đặt "Add a local cluster" ngang hàng EKS/AKS/GKE ([Adding clusters](https://docs.lenshq.io/k8slens/getting-started/add-clusters/)). SFTP của Termius có pane cục bộ ngang hàng pane remote.
   - Đặc biệt: Termius và MobaXterm có nút Local Terminal riêng. VS Code chia cửa sổ thành "local" và "remote".
   - Chỗ nào cục bộ là trường hợp đặc biệt thì có ma sát được ghi lại: issue VS Code về terminal cục bộ trong cửa sổ remote bị đóng "not planned" ([#145642](https://github.com/microsoft/vscode/issues/145642)).
4. **Log và phiên tương tác luôn ở hai chỗ khác nhau, kể cả khi cùng một đích.** Lens mở log tab và Shell như hai hành động riêng trên một pod, cả hai nằm trong Dock ([View logs](https://docs.lenshq.io/k8slens/cluster/view-logs/), [Open Pod Shell](https://docs.lenshq.io/k8slens/how-to/open-pod-shell/)). Android Studio tách Logcat khỏi Running Devices. VS Code tách Output/Debug Console khỏi Terminal. Điều này ủng hộ việc tách **Follow** (Sources) khỏi **Run** (Commands).
5. **Macro và snippet là một thư viện riêng; đích được chọn lúc chạy.** Termius Snippets chạy trong terminal đang mở, trong "all tabs", hoặc từ màn Snippets trên các host được chọn (mở kết nối mới tới chúng), và nhớ được một bộ host mặc định ([Snippets](https://docs.termius.com/terminal/snippets)). MobaXterm macro được ghi từ terminal và "replay later on other servers" ([Features](https://mobaxterm.mobatek.net/features.html)). Mô hình Commands và Command Set hiện tại của log_nsh đã khớp mẫu này.
6. **"Screen" là một năng lực mà nhiều loại đích có, không phải một loại kết nối.** Android Studio mirror màn hình thiết bị ADB. `chrome://inspect` screencast màn hình Android ([Remote debug Android "Screencast"](https://developer.chrome.com/docs/devtools/remote-debugging)). MobaXterm, Royal và RDM coi VNC/RDP là một session type. **[Suy luận]** Nếu log_nsh sau này có Screen cho cả ADB (kiểu scrcpy) lẫn VNC, mô hình capabilities biểu diễn điều đó tự nhiên hơn mô hình per-protocol.
7. **Đọc mọi nguồn vào một timeline thì có tiền lệ, nhưng trộn nhiều nơi trong một view thì ít.** lnav gộp file cục bộ, `host:/path` từ xa, output lệnh, `docker://` và stdin. File khớp format được "collated by time" trong LOG view ([lnav usage](https://docs.lnav.org/en/latest/usage.html)). Logcat thì so sánh hai thiết bị bằng split cạnh nhau chứ không trộn. Ý "Log Space đọc Sources bất kể nguồn gốc" có tiền lệ. Bỏ quy tắc "một Live Log Space chỉ một nơi" thì chưa có bằng chứng ủng hộ rõ.
8. **Kết luận tạm thời [Suy luận]:** ứng viên A được bằng chứng ủng hộ hơn ứng viên B, với bốn chỉnh sửa:
   - Năng lực nên *suy ra từ các kết nối* mà Device có (kiểu Termius: một Host, nhiều protocol, mỗi protocol có port và credential riêng), không phải một danh sách tự do.
   - Serial và cổng debug của browser là "nơi" khác loại, cần quyết định riêng.
   - Nên giữ quy tắc một nơi cho mỗi Live Log Space.
   - "This Computer" nên là Device dựng sẵn. Khác biệt thật giữa local và remote (Live Window, Remote Cache) giữ nguyên, nhưng diễn đạt như khác biệt năng lực chứ không phải khác biệt tên gọi.

## 1. MobaXterm

Nguồn chính: [MobaXterm documentation](https://mobaxterm.mobatek.net/documentation.html), [Features](https://mobaxterm.mobatek.net/features.html), changelog trên [trang tải Home Edition](https://mobaxterm-en.mobatek.net/download-home-edition.html), [blog release 9.0](https://blog.mobatek.net/post/mobaxterm-new-release-9.0).

**(a) Danh từ cấp cao.**
- **Session**: §1.2 liệt kê các loại SSH, Telnet, Rlogin, RDP, VNC, XDMCP, FTP, SFTP, Mosh, Serial. Changelog nói thêm các loại Shell, File, Browser, WSL và AWS S3:
  - 9.0: Shell session chọn được Bash, Cmd, PowerShell, "Ubuntu bash"; thêm session type "File" thử nghiệm.
  - 10.4: AWS S3 thử nghiệm ([blog 10.4](https://blog.mobatek.net/post/mobaxterm-new-release-10.4/)).
  - 12.0: WSL session, "Web Browser session".
  - 23.5: Customizer tắt được "SSH, Serial, Browser, Shell, and WSL sessions".
- **Sessions manager**: tạo, cấu hình và lưu session (§4, phần mở đầu). Mọi session đã chạy được tự động lưu và hiện ở sidebar trái (§1.2).
- **Tab**: mỗi session là một tab, tách ra cửa sổ riêng được (§2.1). "Split" chuyển giữa chế độ multitab, 2 terminal và 4 terminal (§1.3).
- **SSH-browser**: trình duyệt file SFTP/SCP ở sidebar trái, bật theo từng session SSH (§1.6, §4.1).
- **Macros**: có "macros sidebar" (changelog 20.0) và phím Ctrl+Space để chọn và chạy macro (20.3). Tài liệu chính không mô tả các tab của sidebar (Sessions, Tools, Macros, Sftp). **[Không đọc được]** Tôi không tìm được trang chính thức liệt kê các tab này. Bảng dưới không dùng chúng.
- **Bookmarks**: §2.1 nói thiết lập kết nối có thể lưu thành "bookmarks" trong file INI. Tài liệu dùng "bookmark" và "session" gần như thay nhau, không phân biệt rõ.

**(b) Máy cục bộ.** Là trường hợp đặc biệt, nhưng cũng có thể lưu như một session:
- Có terminal cục bộ (Cygwin/Unix tools) với nút "start a new terminal" (changelog 8.0) và phím tắt (§5.3). §2.2 "Local terminal features" mô tả lệnh Unix chạy cục bộ.
- Có "Shell" session type để lưu một shell cục bộ (Bash/Cmd/PowerShell/WSL) như mọi session khác (changelog 9.0, 21.0).
- Từ 26.0, lệnh `livesession` mở một session từ terminal cục bộ (changelog 26.0).
- Kết luận: máy cục bộ vừa là nút toolbar, vừa có thể là một session đã lưu.

**(c) Per-protocol.** Mỗi session là một loại. Hộp thoại VNC chỉ hỏi hostname (§4.5). Một máy có cả SSH và VNC là hai session riêng. Tài liệu không nói thẳng điều này, nhưng không có cơ chế nào gom hai session lại. Các cầu nối được thêm dần:
- 8.0: "shared credentials for multiple sessions".
- 12.0: nhiều gateway hay tunnel tới cùng host dùng chung một transport SSH.
- 26.4: chuột phải trên session SSH để mở session SFTP "with the same parameters".

**(d) Log và tương tác.** MobaXterm không có trình xem log. Mọi thứ là tab tương tác (terminal, RDP, VNC). SSH-browser là panel đi kèm session SSH, không phải tab riêng:
- "Follow SSH path" đặt SSH-browser vào cùng thư mục với terminal (§4.1). Bật mặc định từ 25.2.
- Từ 26.6 nó theo đường dẫn kể cả khi tab browser bị ẩn.
- Từ 26.0 nó theo cả khi đường dẫn đổi bằng macro.

Mẫu này giống "Device Files có thể follow thư mục của Device Shell" trong log_nsh.

**(e) Macro.**
- Features page: ghi lại thao tác gõ trong terminal và phát lại sau đó trên server khác.
- Startup macro gắn vào session SSH, Telnet, RSH, Mosh, Serial và Shell (changelog 9.0). Từ 9.1 chạy đồng thời khi mở nhiều session. Từ 26.6 được giữ lại khi nhân bản session.
- "Graphical macros" ghi và phát lại chuột và bàn phím (24.3).
- Chạy từ dòng lệnh bằng `-runmacro "<name>"` (§5.4).
- **MultiExec** gõ một lần cho mọi terminal đang mở: "write once, execute everywhere" (§1.3, §6.1).

Đích của macro là terminal đang mở hoặc session mà macro gắn vào. Không có khái niệm "chạy macro này trên host X" mà không mở terminal.

**(f) Phàn nàn và ghi chú thiết kế.** Tôi không tìm thấy feature request chính thức về "một session cho nhiều giao thức". Các cầu nối trong changelog (shared credentials, SFTP "same parameters", transport SSH dùng chung) cho thấy nhu cầu tái dùng thông tin host là có thật. **[Suy luận]**

## 2. Termius

Nguồn chính: [Glossary](https://docs.termius.com/getting-started/glossary), [Connecting to a server](https://docs.termius.com/organize-and-connect-to-hosts/connecting-to-a-server), [Snippets](https://docs.termius.com/terminal/snippets), toàn văn tài liệu [llms-full.txt](https://docs.termius.com/llms-full.txt). Tôi đọc 100.000 ký tự đầu trong khoảng 600.000.

**(a) Danh từ cấp cao.** Theo [Glossary](https://docs.termius.com/getting-started/glossary):
- **Vault**: đơn vị tổ chức cao nhất, dùng để phân quyền.
- **Host**: một máy từ xa truy cập qua nhiều giao thức.
- **Group**: tập Host có chung đặc điểm.
- **Snippet**: script shell có nhãn để chạy lặp lại.
- **Port forwarding rule**.
- **Identity**: username, password, key.
- **Known host**.

Các màn hình có tên: Hosts, SFTP, Port Forwarding, Snippets, Keychain, Settings và Session logs (llms-full, các mục tương ứng). Group truyền port, credential, jump host và tuỳ chọn giao thức xuống mọi Host trong nó (llms-full, mục Groups).

**(b) Máy cục bộ.** Ở terminal là trường hợp đặc biệt, ở SFTP là ngang hàng.
- Local Terminal mở bằng nút "Terminal" trên màn Hosts hoặc ⌘/Ctrl+L. Nó dùng shell hệ thống, đổi được ở Settings › Terminal › "Local Terminal Path". Bản Mac App Store và Snap *không có* Local Terminal vì sandbox ([Connecting to a server, "Local Terminal"](https://docs.termius.com/organize-and-connect-to-hosts/connecting-to-a-server)). Nó không phải một Host.
- SFTP trên desktop có hai pane. Mỗi pane là hệ thống file cục bộ hoặc một host; pane cục bộ mở mặc định (llms-full, mục SFTP).
- Serial mở bằng nút "Serial" riêng, không phải giao thức của Host. Tài liệu không nói Serial có lưu được thành Host hay không ([Connecting to a server, "Serial"](https://docs.termius.com/organize-and-connect-to-hosts/connecting-to-a-server)).

**(c) Per-host, giao thức là thuộc tính.** Một Host có thể cấu hình nhiều giao thức, mỗi giao thức có port và credential riêng: SSH (kèm jump host), Mosh, Telnet ([Glossary, "Host"](https://docs.termius.com/getting-started/glossary)). Trên desktop, Mosh bật bằng "Enable Mosh", Telnet thêm bằng "+ Add Telnet" ([Connecting to a server](https://docs.termius.com/organize-and-connect-to-hosts/connecting-to-a-server)). Đây là ví dụ rõ nhất của mô hình "nơi chốn có nhiều kết nối".

**(d) Log và tương tác.** Termius không xem log ứng dụng. "Session logs" là bản ghi các phiên terminal, tự động thu cho mọi host, đồng bộ và chia sẻ với team, tìm kiếm và bookmark được (llms-full, mục Session logs; [Team session logs](https://docs.termius.com/team-collaboration/team-session-logs)). Tức là "log" ở đây là lịch sử phiên tương tác, không phải nguồn log.

**(e) Snippets** ([Snippets](https://docs.termius.com/terminal/snippets)):
- Chạy từ side panel của terminal (Paste hoặc Run trong terminal đang mở), qua Autocomplete, hoặc bằng "Run in all tabs" trên mọi terminal đang mở.
- Chạy từ màn Snippets trên các host được chọn thì *mở kết nối mới* tới chúng. Có thể lưu một bộ host đích mặc định để lần sau chọn sẵn.
- Snippet được gom thành "packages", hoạt động như thư mục.
- Termius chưa hỗ trợ biến trong snippet; cách vòng là `export` trong startup snippet hoặc biến môi trường ở Host.

Port forwarding rule gắn với một host trung gian và bật/tắt bằng double click trên màn Port Forwarding (llms-full, mục Port forwarding).

**(f) Phàn nàn và ghi chú thiết kế.** Tôi không tìm thấy. Giới hạn sandbox của Local Terminal là ghi chú thiết kế duy nhất có tài liệu.

## 3. macOS Console.app

Nguồn chính: [Console User Guide](https://support.apple.com/guide/console/welcome/mac), các trang [Log messages](https://support.apple.com/guide/console/log-messages-cnsl1012/mac) và [Reports](https://support.apple.com/guide/console/reports-cnsl664be99a/mac).

**(a) Danh từ cấp cao.** Mục lục có Log messages, Activities, Reports ([Welcome](https://support.apple.com/guide/console/welcome/mac)). Sidebar có danh sách **Devices** và nhóm **Reports**.

**(b) Máy cục bộ là ngang hàng.** Để xem log, ta chọn thiết bị trong danh sách Devices (Mac, iPhone, iPad, Apple Watch, Apple TV) rồi bấm Start ở toolbar ([Log messages](https://support.apple.com/guide/console/log-messages-cnsl1012/mac)). Cùng một thao tác cho Mac và cho thiết bị kết nối. Nhưng có bất đối xứng về năng lực: trang Reports chỉ nói về máy Mac này (Crash, Spin, Log, Diagnostic Reports, Mac Analytics Data, `system.log`). Các loại report được phân biệt theo user và system, không theo thiết bị ([Reports](https://support.apple.com/guide/console/reports-cnsl664be99a/mac)).

**(c) Per-device.** Console.app chỉ có một loại "kết nối" cho mỗi thiết bị nên câu hỏi per-protocol không đặt ra.

**(d) Log và tương tác.** Console.app chỉ có log (stream) và report (file). Không có shell hay màn hình.

**(e) Macro.** Không có. Chỉ có tìm kiếm đã lưu ([Welcome](https://support.apple.com/guide/console/welcome/mac)).

**(f)** Không tìm thấy. Có một ghi chú: người không phải admin phải nhập tài khoản admin mới xem được log messages ([Log messages](https://support.apple.com/guide/console/log-messages-cnsl1012/mac)).

**[Suy luận]** Console.app là bằng chứng gọn nhất cho "This Computer là một Device như mọi Device". Nó cũng cho thấy năng lực có thể khác nhau giữa máy này và thiết bị khác: Reports chỉ có cho Mac này. UI vẫn giữ một danh sách và một thao tác.

## 4. Royal TS/TSX và Devolutions Remote Desktop Manager

### 4.1 Royal TS/TSX

Nguồn: tài liệu r2021/r2023 trên [docs.royalapps.com](https://docs.royalapps.com/r2023/royalts/toc.html). Các bản này có thể cũ hơn bản hiện hành.

**(a) Danh từ cấp cao.** Document, Folder, **Connection** (mỗi cái là một object type: Remote Desktop, Terminal, File Transfer, Web Page…), Credential, Template, Task, Dynamic Folder:
- Tạo connection bằng cách chọn object type từ menu Add hoặc "Show all Object Types". Connection mới lấy "Default Settings" của type đó ([Getting started › Connections, "Tip"](https://docs.royalapps.com/r2021/royalts/getting-started/connections.html)).
- Dynamic Folder lấy nội dung từ nguồn ngoài qua một script xuất Royal JSON. Mọi object nhập vào đều read-only ([Dynamic Folder](https://docs.royalapps.com/r2021/royalts/reference/organization/dynamic-folder.html)).

**(b) Máy cục bộ là một connection như mọi connection.**
- Shell cục bộ là một Terminal connection có Connection Type "Custom Terminal". Câu trả lời này đến từ một người dùng diễn đàn, không phải tài liệu; trang không đánh dấu người trả lời là nhân viên ([community thread #637](https://community.royalapps.com/t/how-open-session-to-localhost-local-shell/637)).
- Royal TS V26 (blog ngày 2026-06-15) cấu hình được custom terminal executable như `cmd.exe`, `pwsh.exe` để có console tương tác ngay trong Royal TS ([V26 blog](https://royalapps.com/blog/royal-ts-v26-whats-new-in-terminal-and-file-transfer-connections)).

**(c) Per-protocol, có cầu nối.**
- Terminal (Rebex) kết nối Telnet, SSH hoặc serial; port name serial phải bắt đầu bằng COM ([Terminal (Rebex)](https://docs.royalapps.com/r2023/royalts/reference/connections/terminal-rebex.html)).
- Credential có thể lấy từ thư mục cha, đặt theo tên (mỗi thành viên team giữ credential riêng dưới một tên chung), hoặc gõ "?" để chọn lúc kết nối (cùng trang, mục credentials).
- Template dựng được kết nối từ một kết nối *khác type* qua replacement token. Ví dụ: từ một Remote Desktop connection, "Connect using Template" mở trang web iLO của các máy đã chọn ([Working with Templates](https://docs.royalapps.com/r2023/royalts/tutorials/working-with-templates.html)).

**(d) Log và tương tác.** Không có trình xem log. V26 thêm File Browser panel trong phiên terminal SSH và tuỳ chọn để browser "follow" thư mục hiện tại của terminal ([V26 blog](https://royalapps.com/blog/royal-ts-v26-whats-new-in-terminal-and-file-transfer-connections)). Đây là cùng mẫu "Follow SSH path" của MobaXterm.

**(e) Macro và task.** Command Task chạy *trước khi kết nối* và *sau khi ngắt* (ví dụ bật VPN). Key Sequence Task gửi chuỗi phím vào phiên sau khi kết nối, có lệnh WAIT ([Terminal (Rebex), Tasks](https://docs.royalapps.com/r2023/royalts/reference/connections/terminal-rebex.html)). Cả hai gắn vào từng connection.

**(f)** Có một người hỏi trên diễn đàn cách mở shell cục bộ, cho thấy điều này không hiển nhiên trong mô hình per-connection ([thread #637](https://community.royalapps.com/t/how-open-session-to-localhost-local-shell/637)). Ngoài ra không tìm thấy phàn nàn nào khác.

### 4.2 Devolutions Remote Desktop Manager (RDM)

**(a)(c)** Entry được phân loại theo kết nối (RDP, SSH, Web…). Devolutions có hẳn một trang hướng dẫn cho tình huống "host cần nhiều công nghệ truy cập (RDP, SSH, Web…)". Trang đó chỉ ra ba cách ([Multiple types of connections](https://docs.devolutions.net/rdm/knowledge-base/how-to-articles/multiple-types-connections)):

1. **Ad-hoc launch with a template**: template có trường computer là `$HOST$`, mở bằng "Open with a Template" ([trang](https://docs.devolutions.net/rdm/knowledge-base/how-to-articles/multiple-types-connections/ad-hoc-launch-with-a-template.md)).
2. **Folders and dynamic variables**: lưu thông tin ở folder cấp trên; entry con lấy ra qua biến `$COMPUTER_HOSTS$`, `$USERNAMES$`, `$PASSWORDS$`… ([trang](https://docs.devolutions.net/rdm/knowledge-base/how-to-articles/multiple-types-connections/folders-and-dynamic-variables.md)).
3. **Host with templates**: entry "Host Session" gắn nhiều template. Khi mở, người dùng được hỏi chọn template nào ([trang](https://docs.devolutions.net/rdm/knowledge-base/how-to-articles/multiple-types-connections/host-with-templates)).

Ngoài ra có **host linking**: một host entry gom thiết lập kết nối, gắn nhiều loại kết nối (RDP, SSH, PowerShell) "without duplication". Credential gắn với host, nên đổi credential đơn giản hơn ([Host linking and host management](https://docs.devolutions.net/rdm/concepts/intermediate-concepts/host-linking-host-management)).

**(f) Ghi chú thiết kế.** Trang host linking nêu lý do của mô hình: giảm bảo trì, entry nhất quán, nhập môn nhanh hơn cho team quản lý nhiều server (cùng trang). **[Suy luận]** Đây là lời thừa nhận trực tiếp nhất của một nhà phát hành rằng mô hình per-protocol thuần sinh ra trùng lặp. Họ không bỏ per-protocol mà thêm một tầng "host" lên trên.

(Ghi chú về nguồn: một số trang tài liệu Devolutions chứa đoạn văn bản gửi riêng cho "AI agent". Tôi bỏ qua đoạn đó; nó không ảnh hưởng nội dung ở trên.)

## 5. Android Studio: Logcat, Device Explorer, Device Manager, Running Devices

**(a) Danh từ cấp cao.** Mỗi chức năng là một tool window riêng:
- **Logcat**: log thời gian thực. Bắt đầu bằng View › Tool Windows › Logcat ([Logcat, "Get started"](https://developer.android.com/studio/debug/logcat)).
- **Device Explorer**: file của thiết bị. Chọn thiết bị từ drop-down, rồi tạo, lưu, upload, xoá, đồng bộ file ([Device Explorer](https://developer.android.com/studio/debug/device-file-explorer)).
- **Device Manager**: tạo và quản lý AVD, chạy, dừng, xoá dữ liệu emulator ([Create and manage virtual devices, "Run and stop an emulator"](https://developer.android.com/studio/run/managing-avds)). Cũng dùng để ghép đôi Wi-Fi ([Run on a device, "Connect to your device using Wi-Fi"](https://developer.android.com/studio/run/device)).
- **Running Devices**: mirror màn hình thiết bị thật. Ta tương tác trực tiếp: mở app, xoay, gập, chỉnh âm lượng. Bật/tắt từ Running Devices hoặc Device Manager ([Run on a device, "Device mirroring"](https://developer.android.com/studio/run/device)).

**(b) Máy cục bộ.** Máy host không phải "device"; nó là nơi chạy IDE. Một chi tiết lộ ra điều này: `age:` của Logcat so với đồng hồ của *host*, không phải của thiết bị ([Logcat, "Special queries"](https://developer.android.com/studio/debug/logcat)).

**(c) Per-device.** Chỉ có một giao thức (ADB qua USB hoặc Wi-Fi). Thiết bị là tham số mà mỗi tool window tự chọn.

**(d) Log và tương tác.** Tách hẳn. Logcat có nhiều tab ("switch between different devices or queries"). Mỗi split trong một tab có kết nối thiết bị, tuỳ chọn hiển thị và query riêng ([Logcat, "Use Logcat in multiple windows"](https://developer.android.com/studio/debug/logcat)). Khi Logcat khởi động lại, cấu hình phiên (split, filter, view option) được giữ; khi process của app chết rồi chạy lại, Logcat in `PROCESS ENDED` / `PROCESS STARTED` (cùng trang, "Track logs across app crashes and restarts"). Màn hình nằm ở Running Devices, file ở Device Explorer.

**(e) Macro.** Không có trong các trang đã đọc. Query yêu thích (`name:`, gắn sao) được giữ qua mọi project (Logcat, "View query history").

**(f) Ghi chú về bảo mật.** Mirroring có thể tự bật cho mọi thiết bị đã ghép. Với thiết bị nối bằng `adb tcpip`, kênh không mã hoá nên có thể lộ thông tin ([Run on a device, "Privacy notice"](https://developer.android.com/studio/run/device)). Đây là ghi chú liên quan nếu log_nsh thêm Screen.

**[Suy luận]** Tương ứng với log_nsh:

| Android Studio | log_nsh hiện tại |
|---|---|
| Logcat tab/split, mỗi cái một thiết bị | Live Log Space, mỗi cái một Device |
| Device Explorer (drop-down thiết bị) | Device Files trong Device tab |
| Running Devices | (chưa có) Screen |
| Device Manager | Devices dock / Device Settings |

Khác biệt chính: Android Studio đặt *chức năng* lên trước (tool window), còn log_nsh đặt *Device* lên trước (Device tab chứa Files và Shell). Cả hai đều dùng được. Điểm chung: log và màn hình không bao giờ chung một view.

## 6. VS Code Remote Development

**(a) Danh từ cấp cao.**
- **Window**: một cửa sổ là local hoặc được kết nối tới một remote. Remote có thể là SSH, Dev Containers, WSL, Tunnels hoặc Codespaces ([Remote overview, "Getting started"](https://code.visualstudio.com/docs/remote/remote-overview)).
- **Remote Explorer**: có mục SSH Targets (host đã lưu, mở folder từng mở) và Forwarded Ports. Host lưu theo định dạng SSH config ([Remote-SSH](https://code.visualstudio.com/docs/remote/ssh)).
- **Status bar indicator** cho biết đang nối host nào. Bấm vào thì có danh sách lệnh remote (cùng trang).
- **Panel**: chứa output, thông tin debug, lỗi/cảnh báo và terminal ([User interface, "Basic layout"](https://code.visualstudio.com/docs/getstarted/userinterface)).

**(b) Máy cục bộ là trường hợp đặc biệt, có ma sát.**
- Trong cửa sổ remote, Terminal › New Terminal chạy trên remote host ([Remote-SSH](https://code.visualstudio.com/docs/remote/ssh)).
- Muốn làm việc với tài nguyên cục bộ (ví dụ container cục bộ) thì tài liệu khuyên mở một cửa sổ local mới bằng File › New Window ([Remote FAQ, câu về Container Tools](https://code.visualstudio.com/docs/remote/faq)).
- Có lệnh mở terminal cục bộ trong cửa sổ remote, nhưng tài liệu chính không nói đến. Issue xin cấu hình shell cục bộ đó gọi hỗ trợ host shell là "extremely inconsistent and unintuitive". Issue bị đóng "not planned" ngày 2024-12-10 vì không đủ upvote ([#145642](https://github.com/microsoft/vscode/issues/145642)). Một issue khác: split terminal cục bộ với terminal docker báo lỗi thư mục home cục bộ không tồn tại trong container; đã sửa năm 2021 ([#123926](https://github.com/microsoft/vscode/issues/123926)).

**(c) Per-target.** Một SSH target là một host. Tài liệu không mô tả việc gom nhiều loại remote của cùng một máy.

**(d) Log và tương tác.**
- Extension chia hai phía: "UI" luôn chạy trên máy local, "Workspace" chạy nơi workspace nằm. Debugger là năng lực của Workspace extension ([Supporting Remote Development, "Architecture and extension kinds"](https://code.visualstudio.com/api/advanced-topics/remote-extensions)).
- Log của extension host remote nằm ở *Output channel* "Remote Extension Host", chọn từ dropdown của Output view. Chỉ thấy "Log (Extension Host)" nghĩa là chỉ có host local ([Remote troubleshooting, "Reporting issues"](https://code.visualstudio.com/docs/remote/troubleshooting)).
- Log nằm ở Output, tương tác nằm ở Terminal, hai tab cạnh nhau trong Panel.

**(e) Macro.** Ngoài phạm vi các trang đã đọc. Tôi không đọc phần Tasks.

**(f) Phàn nàn.** Xem (b): terminal cục bộ trong cửa sổ remote. **[Suy luận]** Mô hình "một cửa sổ = một nơi" của VS Code rất giống quy tắc "một Live Log Space = một nơi" của log_nsh. Ma sát xuất hiện đúng ở chỗ người dùng cần *nơi thứ hai* (máy local) trong cùng cửa sổ.

## 7. Lens (Kubernetes IDE)

Nguồn: [docs.lenshq.io](https://docs.lenshq.io/). docs.k8slens.dev chuyển hướng về đây.

**(a) Danh từ cấp cao.** Bố cục gồm Title Bar, Hotbar (cluster yêu thích), Command Panel (mở mọi view, dẫn tới Navigator), Tab Bar (chuyển giữa view của các cluster), Workspace (bảng, biểu đồ) và **Dock** (công cụ tiện ích như terminal, log viewer) ([Lens K8S IDE layout](https://docs.lenshq.io/k8slens/using-lens/layout/)). Dữ liệu tổ chức theo cluster → resource (Workloads › Pods…).

**(b) Máy cục bộ là ngang hàng.**
- "Add a local cluster" (từ kubeconfig) nằm cùng danh sách với EKS, AKS, GKE, OpenShift, không có thứ bậc ([Adding clusters](https://docs.lenshq.io/k8slens/getting-started/add-clusters/)).
- Terminal mở từ một cluster view bằng "New tab › Terminal session" hoặc ⌘⇧, trong tab cluster ([Terminal](https://docs.lenshq.io/k8slens/using-lens/terminal/)). Trang không nói terminal chạy cục bộ với context của cluster hay không.

**(c) Per-target.** Cluster là đích. Năng lực nằm ở *resource* bên trong cluster.

**(d) Log và tương tác là hành động trên resource.**
- Log: Workloads › Pods, chọn pod, More Actions › Log. Log mở trong log tab, có drop-down Pod và Container để chuyển ([View logs](https://docs.lenshq.io/k8slens/cluster/view-logs/)).
- Shell: chuột phải pod › Shell ([Open Pod Shell](https://docs.lenshq.io/k8slens/how-to/open-pod-shell/)).
- Port forward: từ Pod Details › Container. Phiên đang chạy liệt kê ở tab Port Forwarding, mở, sửa, dừng hoặc xoá được ([Port forwarding](https://docs.lenshq.io/k8slens/cluster/use-port-forwarding/)).
- Cả log và terminal là tab trong Dock ([layout](https://docs.lenshq.io/k8slens/using-lens/layout/)).

**(e) Macro.** Không có trong các trang đã đọc. Hành động gắn vào loại resource (menu chuột phải).

**(f)** Không tìm thấy.

**[Suy luận]** Lens là ví dụ thuần nhất của mô hình "nơi chốn có năng lực": đích → resource → hành động (Log, Shell, Forward). Log là một *view* của resource; Shell và Forward là *hành động*. Cả hai mở thành tab trong cùng một Dock, nhưng là hai loại tab khác nhau.

## 8. Công cụ thêm

### 8.1 Chrome `chrome://inspect` (remote targets)

- Trang Devices liệt kê từng thiết bị theo model và serial, kèm phiên bản Chrome. Mỗi tab đang mở có một mục riêng với nút Inspect ([Remote debug Android, "Step 1/Step 2"](https://developer.chrome.com/docs/devtools/remote-debugging)).
- "Toggle Screencast" hiện màn hình Android ngay trong DevTools; click thành tap (cùng trang, mục Screencast).
- Một Chrome khác (ví dụ trên `localhost:PORT`) được thêm qua "Discover network targets › Configure" và hiện thành một remote target mới ([Access local servers, "Case 1"](https://developer.chrome.com/docs/devtools/remote-debugging/local-server)).

**[Suy luận]** Mô hình là thiết bị → các browser tab, với "Screen" là năng lực của thiết bị. Một Chrome cục bộ qua cổng debug được đối xử như một target ngang hàng. Browser Device hiện tại của log_nsh ("`host:port` của cổng debug") chính là mục "network target" này.

### 8.2 lnav

- Đường dẫn từ xa có dạng `[user@]host:/path` (cú pháp scp). lnav chép một chương trình tailer vào home của user trên máy đó ([usage, "Remote Files"](https://docs.lnav.org/en/latest/usage.html)).
- Output của lệnh được bắt lại, stdout và stderr ghi riêng. stdin được gán timestamp lúc từng dòng đến. URL `docker://<container>` chạy `docker logs`. Có thể định nghĩa URL scheme riêng (cùng trang, các mục tương ứng).
- File khớp format được "collated by time" trong LOG view (cùng trang).

**[Suy luận]** lnav là tiền lệ cho "Log Space đọc Sources bất kể nguồn gốc": file cục bộ, file từ xa, output lệnh và container đều là nguồn, và tên nguồn mang theo nơi chốn (`host:/path`, `docker://name`).

### 8.3 Windows Terminal profiles

Windows Terminal tự sinh profile cho các shell đã cài: WSL, PowerShell, Azure Cloud Shell. Danh sách generator có cả `Windows.Terminal.SSH` ([Dynamic profiles](https://learn.microsoft.com/en-us/windows/terminal/dynamic-profiles)). Profile là một dòng lệnh. Shell cục bộ và SSH là các profile ngang hàng. Đây là mô hình per-"command line", gần ứng viên B nhất, nhưng chỉ cho terminal.

## 9. Bảng so sánh

| Công cụ | (a) Danh từ cấp cao | (b) Máy cục bộ | (c) Per-host hay per-protocol | (d) Log/stream ở đâu; tương tác ở đâu | (e) Macro/snippet: ở đâu, nhắm gì |
|---|---|---|---|---|---|
| MobaXterm | Session (theo type), Tab, SSH-browser, Macros, MultiExec | Đặc biệt (nút terminal) **và** lưu được thành "Shell"/"WSL" session | Per-protocol, thêm dần cầu nối (shared credentials, "SFTP same parameters") | Không có log viewer; mọi thứ là tab tương tác; SSH-browser follow terminal | Macro ghi từ terminal, phát lại trên server khác, startup macro gắn session; MultiExec gõ cho mọi terminal |
| Termius | Vault, Group, Host, Snippet, Port forwarding rule, Identity | Đặc biệt ở terminal (nút, không phải Host); ngang hàng ở SFTP (pane cục bộ) | **Per-host**, nhiều giao thức mỗi host; Serial đứng riêng | Không có log app; "Session logs" là bản ghi phiên terminal | Snippet: terminal hiện tại, all tabs, hoặc host được chọn (mở kết nối mới), nhớ host mặc định |
| Console.app | Devices, Log messages, Activities, Reports | **Ngang hàng** trong Devices; Reports chỉ cho Mac này | Per-device (một loại kết nối) | Chỉ log stream và report | Không có (tìm kiếm đã lưu) |
| Royal TS/TSX | Document, Folder, Connection (typed), Credential, Template, Task, Dynamic Folder | Một connection như mọi cái ("Custom Terminal") | Per-protocol; Template dựng kết nối khác type từ kết nối có sẵn; credential theo folder hoặc theo tên | Không có log viewer; V26 có file browser follow terminal | Command Task (trước/sau kết nối), Key Sequence Task gắn từng connection |
| Devolutions RDM | Entry (typed), Folder, Template, **Host** (host linking) | Không tìm hiểu | Per-protocol + tầng Host gom nhiều kết nối "without duplication"; 3 cách mô hình hoá nhiều giao thức | Không tìm hiểu | Template với `$HOST$` |
| Android Studio | Logcat, Device Explorer, Device Manager, Running Devices (tool window theo chức năng) | Không phải device (là nơi chạy IDE) | Per-device, thiết bị là tham số của từng tool window | Logcat (tab/split, mỗi split một thiết bị); màn hình ở Running Devices; file ở Device Explorer | Không có; query yêu thích |
| VS Code Remote | Window (local hoặc một remote), Remote Explorer, Panel (Output, Debug Console, Terminal, Ports) | Đặc biệt; terminal local trong cửa sổ remote kém hỗ trợ (issue đóng "not planned") | Per-target (SSH host, container, WSL, tunnel) | Output channel (dropdown) và Debug Console; Terminal riêng | (không đọc) |
| Lens | Cluster, Resource, Dock (terminal, log), Port Forwarding | **Ngang hàng** ("local cluster" cạnh EKS/AKS/GKE) | Per-target; năng lực nằm ở resource | Log tab và Shell là hành động trên pod, đều là tab trong Dock | Hành động theo loại resource |
| Chrome inspect | Device → tabs (targets), Inspect, Screencast | Chrome cục bộ là network target ngang hàng | Per-device; tab là nguồn | Console của tab nằm trong DevTools; màn hình là screencast | — |
| lnav | File/URL (local, `host:/path`, `docker://`, lệnh, stdin) | Ngang hàng; nơi chốn nằm trong tên nguồn | Per-source | Mọi nguồn gộp theo thời gian trong LOG view | — |

## 10. Implications cho log_nsh

### 10.1 Hai mô hình: per-host + capabilities và per-protocol session

| Tiêu chí | Per-host + capabilities (A) | Per-protocol session (B) | Bằng chứng |
|---|---|---|---|
| Một máy có SSH và VNC | Một Device, hai kết nối, năng lực Shell + Files + Sources + Screen | Hai mục, ví dụ `prod-2` và `prod-2 VNC`, lặp địa chỉ và credential | Termius Host đa giao thức; RDM host linking để tránh trùng lặp; MobaXterm và Royal phải thêm cầu nối |
| Thêm loại kết nối mới (VNC, sau này RDP) | Thêm một loại kết nối và năng lực mà nó mở; UI của Device tab có thêm một phần | Thêm một type; mỗi type có tab riêng, không đụng gì khác | MobaXterm thêm type dễ dàng (Shell, Browser, WSL, S3) |
| Mô hình tinh thần | "Tôi làm việc với máy X" | "Tôi mở kết nối loại Y tới X" | Lens, Console.app, Android Studio xoay quanh thiết bị/đích; MobaXterm, Royal, Windows Terminal xoay quanh session/profile |
| Macro nhắm vào gì | Device (chọn lúc chạy), kiểu Termius | Terminal đang mở hoặc session mà macro gắn vào, kiểu MobaXterm | Termius Snippets; MobaXterm Macros |
| Máy cục bộ | Device dựng sẵn ngang hàng | Một type "Shell"/"Local" và một nút toolbar | Console.app, Lens: ngang hàng; MobaXterm: cả hai |
| Rủi ro | Device tab phức tạp hơn; năng lực khác nhau giữa các Device; phải định nghĩa "nơi" cho Serial và Browser | Lặp mục; khó trả lời "log của máy này ở đâu, màn hình của nó ở đâu" | **[Suy luận]** |

**[Suy luận]** Bằng chứng nghiêng về A cho log_nsh vì ba lý do:

1. log_nsh xoay quanh *đọc log của một nơi* (Live Log Space một nơi, Terminal trên Device của Log Space, Device Variables theo Device). Các công cụ xoay quanh việc xem (Console.app, Lens, Android Studio, Chrome inspect) đều đặt nơi chốn lên trước.
2. Các công cụ per-protocol đều phải tự xây lại tầng "host" (RDM, Royal templates, MobaXterm shared credentials).
3. VNC trên một máy đã có SSH là đúng tình huống mà B buộc phải lặp mục.

Nhưng A chỉ đúng nếu **năng lực được suy ra từ các kết nối** mà Device có, như Termius (mỗi giao thức có port và credential riêng trong một Host), chứ không phải một danh sách năng lực tự do. "Device = nơi chốn + một hay nhiều Connection; năng lực = hợp của những gì các Connection đó mở ra" vẫn giữ được ý "mỗi Connection Type biết nó mở cái gì" của mô hình hiện tại.

### 10.2 Devices

- **Bằng chứng ủng hộ:**
  - Device là nơi chốn (Termius Host, RDM Host, Lens cluster, Console.app device).
  - Một Device có nhiều cách vào, mỗi cách có port và credential riêng (Termius).
  - Danh sách phẳng có tìm kiếm; Termius có group, nhưng log_nsh đã quyết không có Device Group.
- **Bằng chứng phản đối hoặc cần cân nhắc:**
  - Định nghĩa hiện tại của Device ("đúng một Connection Type") là mô hình B. Đổi sang A là đổi mô hình dữ liệu: Device có danh sách Connection.
  - RDM chọn cách giữ entry per-protocol và *thêm* Host lên trên. Đó là đường di chuyển ít rủi ro hơn **[Suy luận]**.
- **Quyết định mở:**
  1. Device có nhiều Connection (kiểu Termius), hay giữ một Connection Type mỗi Device và thêm khái niệm "cùng máy" (kiểu RDM host linking)?
  2. Serial: cổng serial gắn vào máy nào thì thuộc máy đó. Thường đó là máy này, nên Serial có thể là một Source của This Computer chứ không phải một Device riêng **[Suy luận]**. Termius cũng để Serial ngoài Host. Nhưng một Serial Stream còn có cấu hình (baud, parity…) và tên riêng; người dùng có thể nghĩ về "con board" như một thiết bị. Cần hỏi người dùng.
  3. Telnet với Log Command: là một Connection của một máy (như Termius "+ Add Telnet") hay một Device riêng?

### 10.3 Log Space

- **Bằng chứng ủng hộ:**
  - "Log Space đọc Sources bất kể loại": lnav gộp file, `host:/path`, output lệnh, `docker://`, stdin.
  - Mọi công cụ đều tách log khỏi phiên tương tác (Lens, Android Studio, VS Code).
  - Tên nguồn mang theo nơi chốn (`<device> › <host/path>`, `<device>$ <command>` trong log_nsh; `host:/path` trong lnav).
- **Bằng chứng phản đối:**
  - "Bất kể nguồn gốc" theo nghĩa *trộn nhiều nơi trong một Live Log Space* không có tiền lệ mạnh. Logcat so hai thiết bị bằng split cạnh nhau, không trộn. VS Code giữ một nơi cho mỗi cửa sổ.
  - Terminal của log_nsh cần "Device của Log Space". Lệch đồng hồ giữa các máy là thật (ghi chú `log-debugging-user-behavior.md`, rule L8).
- **Đề xuất [Suy luận]:** đọc "bất kể nguồn gốc" là bất kể *loại Source* (file, output lệnh, Logcat, serial, browser tab), không phải bất kể *nơi*. Giữ quy tắc một nơi cho mỗi Live Log Space. Khi This Computer thành Device, quy tắc rút gọn thành "never mixes Devices", bỏ được vế "nor this computer with a Device".
- **Quyết định mở:**
  1. Có cho Static Log Space gộp Remote Copy từ nhiều Device (hiện đã cho) và Live Log Space vẫn một nơi không? Bằng chứng ủng hộ giữ nguyên.
  2. So sánh hai nơi có nên làm kiểu Logcat split (hai Log Space cạnh nhau) thay vì trộn không?

### 10.4 Commands

- **Bằng chứng ủng hộ việc tách Follow (Sources) và Run (Commands):**
  - Lens: Log là view của resource, Shell và Forward là hành động.
  - Termius Snippets và MobaXterm Macros là thư viện riêng, đích chọn lúc chạy.
  - Termius "Run" trên host được chọn mở kết nối mới; log_nsh đã làm đúng như vậy: "Run on" và kết nối trước khi chạy.
  - Termius nhớ host đích mặc định, tương ứng với Devices của Command Set.
- **Phản đối hoặc cần cân nhắc:** hiện có một vật lai là Remote Command và Local Command: một *lệnh* mà output của nó là *Source*. Ở lnav, output lệnh là một nguồn như file. **[Suy luận]** Cách tách sạch:
  - "Command output" là một loại Source (Follow), được tạo bằng cách gõ lệnh trong Device Files hoặc New Log Space, như hiện tại.
  - Terminal Command là hành động (Run). Kết quả của nó là "các dòng nó gây ra" trong Log Space, như hiện tại.
  
  Hai khái niệm này đã tách trong `CONTEXT.md`. Thứ thay đổi chỉ là gộp tên Local Command và Remote Command thành một "Command Source trên Device X".
- **Quyết định mở:**
  1. Có cần MultiExec hoặc "Run in all tabs" (chạy một Terminal Command trên nhiều Device cùng lúc) không? Hai công cụ terminal lớn đều có, nhưng log_nsh không phải công cụ terminal.
  2. Startup macro gắn vào Device (kiểu MobaXterm, Royal Key Sequence Task) có cần không, hay `/launch` của Project đã đủ?

### 10.5 This Computer

- **Bằng chứng ủng hộ việc biến nó thành Device dựng sẵn:**
  - Console.app: Mac nằm trong cùng danh sách Devices.
  - Lens: local cluster ngang hàng.
  - Termius SFTP: pane cục bộ ngang hàng.
  - Chrome inspect: Chrome cục bộ là một target.
  - Ma sát có tài liệu khi cục bộ là trường hợp đặc biệt: VS Code #145642 bị đóng "not planned"; Termius Local Terminal không phải Host và vắng trong bản sandbox; câu hỏi diễn đàn Royal về cách mở shell cục bộ.
- **Bằng chứng nói phải giữ khác biệt:** Console.app vẫn có năng lực khác nhau giữa Mac này và thiết bị khác (Reports chỉ cho Mac). Với log_nsh, Local Live File không có Live Window hay Clear vì được đọc nguyên từ đĩa. Local Command chạy qua shell của người dùng trong một thư mục đã chọn. Terminal hiện không có cho Live Log Space trên máy này. Đây là khác biệt *năng lực*, nên diễn đạt như năng lực của This Computer chứ không như hai bộ danh từ khác nhau **[Suy luận]**.
- **Quyết định mở:**
  1. This Computer có Device Shell và Terminal không? Nếu có, Terminal trên Live Log Space cục bộ sẽ chạy `!` cục bộ, và Terminal Command "runs on whichever Device… (or this computer)" bỏ được ngoặc đơn.
  2. This Computer có xoá hay đổi tên được không (Console.app: không), và có xuất hiện trong danh sách cho agent (MCP "Allow devices") không? Cần quy tắc riêng vì chạy lệnh cục bộ rủi ro hơn.
  3. Device Files của This Computer có thay file picker hệ thống không, hay chỉ là một cách mở khác?

### 10.6 Browser

- **Bằng chứng:** Chrome inspect mô hình hoá thiết bị → browser tab, và coi một Chrome cục bộ qua cổng debug là một target như thiết bị Android. Android Studio và Chrome inspect cho thấy Chrome *trên điện thoại* cũng là target qua USB.
- **[Suy luận]** Trong mô hình A, "Browser" là một *Connection* (cổng debug `host:port`) của một nơi:
  - Browser do app tự mở với profile riêng là This Computer › Browser.
  - Browser của máy khác là `<device>` › Browser.
  - Sau này, Chrome trên thiết bị ADB có thể là một Connection Browser của Device ADB đó.
  
  Mỗi browser tab là một Source. Điều này đã đúng với Browser Console hiện tại.
- **Phản đối:** Browser Device hiện là "a program on a machine" với vòng đời riêng (app mở nó, quit app thì browser vẫn mở). Gom nó vào This Computer làm Device tab của This Computer nặng thêm.
- **Quyết định mở:** Browser là một Connection của Device (A), hay vẫn là Device riêng loại "chương trình" (B)? Nếu một máy có thể có nhiều browser với nhiều cổng thì cần cho phép nhiều Connection Browser trên một Device.

### 10.7 VNC

- **Bằng chứng:** MobaXterm, Royal và RDM coi VNC (và RDP) là một session type ngang SSH. Android Studio coi màn hình là một tool window (Running Devices) của một thiết bị đã có, bật từ Device Manager. Chrome inspect coi screencast là một nút trên thiết bị. Không công cụ nào đặt màn hình cùng view với log.
- **[Suy luận]** Trong log_nsh, VNC hợp nhất với vai trò một năng lực **Screen** trong Device tab, cạnh Device Files và Device Shell. Nó không bao giờ là Source của Log Space. Mô hình A có lợi thực sự ở đây: Screen của một Device đến từ VNC hoặc từ ADB mirroring, và người dùng xem log của máy X cạnh màn hình của máy X mà không cần mục thứ hai.
- **Ràng buộc cần nhớ:** người dùng chạy trên Windows 11 Cloud PC không có GPU (renderer phải ổn trên WARP), nên chi phí vẽ framebuffer cần đo trước. Android Studio có ghi chú bảo mật về mirroring qua kênh không mã hoá; VNC cũng thường không mã hoá nếu không đi qua SSH tunnel.
- **Quyết định mở:**
  1. Screen nằm trong Device tab (như Device Shell) hay là tab riêng (như Running Devices)?
  2. VNC đi qua SSH tunnel của cùng Device (chỉ mô hình A làm tự nhiên được) hay kết nối thẳng?
  3. Có làm Screen cho ADB trước VNC không? Analogue Android Studio cho thấy nhu cầu xem màn hình khi tái hiện lỗi là có thật.

### 10.8 Tóm tắt các quyết định mở

1. Device có nhiều Connection (A, kiểu Termius) hay một Connection Type kèm "cùng máy" (B+, kiểu RDM)?
2. Serial là Source của This Computer hay Device riêng?
3. Browser là Connection của một Device hay Device riêng?
4. Giữ "một nơi cho mỗi Live Log Space" (bằng chứng ủng hộ giữ)?
5. This Computer có Shell, Terminal và quyền cho agent không?
6. Screen (VNC, ADB mirroring) nằm ở đâu trong Device tab, và đi qua SSH tunnel không?
7. Local Command và Remote Command gộp thành "Command Source" của một Device?

## 11. Quyết định của người dùng (2026-12-15)

Người dùng đã chốt bảy câu hỏi ở mục 10.8. Chưa có ADR; `CONTEXT.md` chưa đổi.

1. **Device giữ một Connection Type, thêm link "cùng máy" (kiểu RDM host linking).** Đây không phải mô hình A thuần (nhiều Connection trong một Device). Các Device link vào cùng một máy dùng chung địa chỉ và credential, và danh sách Devices gom chúng theo máy.
2. **Serial là Device của con board**, link vào máy là con board đó. Nếu board có thêm SSH hoặc Telnet thì đó là Device khác, link vào cùng máy.
3. **Browser là Device link vào máy chạy nó**: This Computer, prod-2, sau này một thiết bị ADB. Mỗi browser tab vẫn là một Source.
4. **Một Live Log Space theo Source từ nhiều Device trên một timeline** (sửa lại cùng ngày, xem đoạn "Sửa quyết định 4" bên dưới). Ban đầu quyết định này là "giữ một nơi", nhưng điều đó trái với quyết định ngày 2026-12-13 và change `multi-device-live-space`.
5. **This Computer là Device dựng sẵn, chỉ đọc file** (sửa lại cùng ngày, xem "Sửa quyết định 5 và 7" bên dưới). Không xoá hay đổi tên được. Không có Device Shell, không có Terminal, app không chạy lệnh nào trên máy này.
6. **Screen (VNC, sau này ADB mirroring) là tab riêng ở tab strip**, mở từ Device, đặt được cạnh tab Log Space. Nếu máy có một Device SSH được link thì VNC đi qua SSH tunnel của nó. Nếu không thì kết nối thẳng và cảnh báo là kết nối không mã hoá. Screen không bao giờ là Source của Log Space.
7. **Không có Local Command; Remote Command giữ nguyên** (sửa lại cùng ngày). Output của chương trình trên máy này được đọc bằng cách người dùng ghi nó ra file, rồi app Follow file đó.

**Sửa quyết định 4 (2026-12-15, sau khi đối chiếu):** quyết định "một nơi cho mỗi Live Log Space" (kể cả cách hiểu "nơi = máy") bị bỏ. Lý do: ngày 2026-12-13 người dùng đã chấp nhận cho Live Log Space theo nhiều Device (xem request đi qua nhiều service), và change `multi-device-live-space` được viết cho việc đó. Nhận định ở TL;DR mục 7 và mục 10.3 rằng "trộn nhiều nơi ít tiền lệ" là quá tay: lnav đọc `host:/path` từ nhiều máy vào cùng một view. Từ nay:

- Một Live Log Space theo Source từ bất kỳ Device nào, mỗi Device có độ lệch giờ riêng (theo `multi-device-live-space`).
- Vì This Computer là một Device, vế "không trộn file local với file trên Device" trong `multi-device-live-space` không còn lý do để giữ **[Suy luận, cần sửa trong change đó]**.
- Terminal của Live Log Space nhiều Device chạy trên Device của dòng đang chọn, hoặc hỏi Device (đã viết trong `multi-device-live-space`).
- Machine (nhóm link) chỉ còn dùng để gom Device trong sidebar, dùng chung địa chỉ/credential, và chọn SSH tunnel cho Screen. Nó không phải ranh giới của Log Space.
- Trên canvas thiết kế, artboard New Live Log Space (bắt chọn máy trước) và Commands (làm mờ Log Space của máy khác) cần sửa theo điều này.

**Sửa quyết định 5 và 7 (2026-12-15):** người dùng chọn không để app chạy lệnh trên máy này. Lý do:

- Chạy lệnh local cần code riêng cho shell và cách dừng cây tiến trình của từng hệ điều hành (`$SHELL -lc` và process group; PowerShell và Job Object).
- Local Command đóng stdin, nên `flutter run` mất hot reload (`r`/`R`). Người dùng muốn giữ terminal của chính họ.
- Chương trình chạy độc lập với app log; file vẫn còn khi app tắt và mở lại.
- Không còn rủi ro agent chạy lệnh trên máy này. ADR-0027 không còn áp dụng cho máy này.

Cách làm:

- Người dùng chạy chương trình trong terminal của họ và ghi output ra file, ví dụ `flutter run 2>&1 | tee app.log`. App Follow file đó như Local Live File.
- This Computer có mục "Follow output of a program": hiện lệnh mẫu theo hệ điều hành để copy (`| tee` cho macOS/Linux; `Tee-Object` kèm cách ép UTF-8 cho Windows) và Follow file đó ngay, kể cả khi file chưa có.
- Chọn file trên máy này bằng hộp Open của hệ điều hành, không có cây thư mục trong app.
- **Luật mới cần thêm vào `merged-timeline`:** dòng mới được ghi vào một Local Live File đang Follow mà không có timestamp thì lấy giờ lúc app đọc được nó, như Serial Stream. Không có luật này thì output của `print`/`console.log` nằm cuối canvas với cờ "No timestamps", không xen được với log khác.
- **Cần kiểm tra:** Windows PowerShell 5.1 ghi `>` và `Tee-Object` thành UTF-16; app có đọc được không. PowerShell 7 ghi UTF-8.

**Việc tiếp theo:** viết ADR cho mô hình này rồi cập nhật các mục Device, Connection Type, Live Log Space, Local Command, Remote Command, Terminal, Browser Console trong `CONTEXT.md`. Hai change đang mở cần xử lý: `local-command` dừng hoặc bỏ; `multi-device-live-space` bỏ vế "không trộn local với Device".

## Sources

Mọi nguồn được đọc ngày 2026-12-15.

**MobaXterm**
- MobaXterm documentation (§1.2, §1.3, §1.6, §2.1, §2.2, §4, §4.1, §4.5, §5.3, §5.4, §6.1): https://mobaxterm.mobatek.net/documentation.html
- MobaXterm features: https://mobaxterm.mobatek.net/features.html
- Changelog trên trang tải Home Edition (8.0, 9.0, 9.1, 12.0, 20.0, 20.3, 21.0, 23.5, 24.3, 25.2, 26.0, 26.4, 26.6): https://mobaxterm-en.mobatek.net/download-home-edition.html
- Blog release 9.0: https://blog.mobatek.net/post/mobaxterm-new-release-9.0
- Blog release 10.4: https://blog.mobatek.net/post/mobaxterm-new-release-10.4/
- **[Không đọc được]** Không tìm được trang chính thức mô tả các tab của sidebar trái (Sessions, Tools, Macros, Sftp).

**Termius**
- Glossary: https://docs.termius.com/getting-started/glossary
- Connecting to a server ("Local Terminal", "Serial"): https://docs.termius.com/organize-and-connect-to-hosts/connecting-to-a-server
- Snippets: https://docs.termius.com/terminal/snippets
- Toàn văn tài liệu (mục Groups, Hosts, SFTP, Port forwarding, Session logs; chỉ đọc 100.000 ký tự đầu): https://docs.termius.com/llms-full.txt
- Team session logs: https://docs.termius.com/team-collaboration/team-session-logs

**macOS Console**
- Console User Guide: https://support.apple.com/guide/console/welcome/mac
- Log messages: https://support.apple.com/guide/console/log-messages-cnsl1012/mac
- Reports: https://support.apple.com/guide/console/reports-cnsl664be99a/mac

**Royal TS/TSX**
- Getting started › Connections (r2021): https://docs.royalapps.com/r2021/royalts/getting-started/connections.html
- Working with Templates (r2023): https://docs.royalapps.com/r2023/royalts/tutorials/working-with-templates.html
- Terminal (Rebex) (r2023): https://docs.royalapps.com/r2023/royalts/reference/connections/terminal-rebex.html
- Dynamic Folder (r2021): https://docs.royalapps.com/r2021/royalts/reference/organization/dynamic-folder.html
- Community thread #637 (shell cục bộ): https://community.royalapps.com/t/how-open-session-to-localhost-local-shell/637
- Royal TS V26 blog (2026-06-15): https://royalapps.com/blog/royal-ts-v26-whats-new-in-terminal-and-file-transfer-connections

**Devolutions RDM**
- Host linking and host management: https://docs.devolutions.net/rdm/concepts/intermediate-concepts/host-linking-host-management
- Multiple types of connections: https://docs.devolutions.net/rdm/knowledge-base/how-to-articles/multiple-types-connections
- Host with templates: https://docs.devolutions.net/rdm/knowledge-base/how-to-articles/multiple-types-connections/host-with-templates
- Ad-hoc launch with a template: https://docs.devolutions.net/rdm/knowledge-base/how-to-articles/multiple-types-connections/ad-hoc-launch-with-a-template.md
- Folders and dynamic variables: https://docs.devolutions.net/rdm/knowledge-base/how-to-articles/multiple-types-connections/folders-and-dynamic-variables.md

**Android Studio**
- Logcat ("Use Logcat in multiple windows", "Special queries", "Track logs across app crashes and restarts", "View query history"): https://developer.android.com/studio/debug/logcat
- Device Explorer: https://developer.android.com/studio/debug/device-file-explorer
- Run on a device ("Connect to your device using Wi-Fi", "Device mirroring", "Privacy notice"): https://developer.android.com/studio/run/device
- Create and manage virtual devices ("Run and stop an emulator"): https://developer.android.com/studio/run/managing-avds

**VS Code**
- Remote Development overview: https://code.visualstudio.com/docs/remote/remote-overview
- Remote - SSH: https://code.visualstudio.com/docs/remote/ssh
- Remote FAQ: https://code.visualstudio.com/docs/remote/faq
- Remote troubleshooting ("Reporting issues"): https://code.visualstudio.com/docs/remote/troubleshooting
- Supporting Remote Development ("Architecture and extension kinds"): https://code.visualstudio.com/api/advanced-topics/remote-extensions
- User interface ("Basic layout"): https://code.visualstudio.com/docs/getstarted/userinterface
- Issue #145642: https://github.com/microsoft/vscode/issues/145642
- Issue #123926: https://github.com/microsoft/vscode/issues/123926

**Lens**
- Layout: https://docs.lenshq.io/k8slens/using-lens/layout/
- Terminal: https://docs.lenshq.io/k8slens/using-lens/terminal/
- View logs: https://docs.lenshq.io/k8slens/cluster/view-logs/
- Open Pod Shell: https://docs.lenshq.io/k8slens/how-to/open-pod-shell/
- Port forwarding: https://docs.lenshq.io/k8slens/cluster/use-port-forwarding/
- Adding clusters: https://docs.lenshq.io/k8slens/getting-started/add-clusters/
- Headlamp: trang chủ tài liệu (https://headlamp.dev/docs/latest/) không có nội dung về logs, exec hay port-forward; không dùng.

**Công cụ thêm**
- Chrome, Remote debug Android devices: https://developer.chrome.com/docs/devtools/remote-debugging
- Chrome, Access local servers and Chrome instances: https://developer.chrome.com/docs/devtools/remote-debugging/local-server
- lnav usage ("Remote Files", command output, stdin, Docker logs, custom URL schemes): https://docs.lnav.org/en/latest/usage.html
- Windows Terminal dynamic profiles: https://learn.microsoft.com/en-us/windows/terminal/dynamic-profiles

**Trong repo**
- `CONTEXT.md` (Device, Connection Type, Live Log Space, Local Command, Remote Command, Device Shell, Terminal, Terminal Command, Command Set, Browser Console, Device Files, Connect)
- `docs/research/log-debugging-user-behavior.md`
