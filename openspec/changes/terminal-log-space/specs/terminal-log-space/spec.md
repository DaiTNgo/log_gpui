## ADDED Requirements

### Requirement: Tạo Terminal Log Space từ Open picker
Phần máy này của Open picker SHALL có mục "Terminal…". Mục này SHALL NOT hỏi gì: nó SHALL tạo ngay một Live Log Space mới có một Log Terminal, khởi động shell ở thư mục nhà của người dùng, mở tab của Log Space, mở bảng Log Terminal và đặt focus vào ô nhập. Mục "Follow output of a program…" SHALL vẫn còn, và hộp của nó SHALL thêm dòng "Or run it in a Terminal Log Space."

#### Scenario: Tạo mới
- **WHEN** người dùng chọn "Terminal…" trong Open picker
- **THEN** không có hộp thoại nào, một Live Log Space mới tên "Terminal" mở ra, bảng Log Terminal đang mở với prompt `This Mac ~ ›` và ô nhập có focus

#### Scenario: Follow output of a program vẫn còn
- **WHEN** người dùng mở "Follow output of a program…"
- **THEN** hộp vẫn hiện lệnh mẫu với `tee`, và có thêm dòng "Or run it in a Terminal Log Space."

### Requirement: Nút Terminal trên top bar
Top bar của Terminal Log Space SHALL có nút "Terminal" ở chỗ mà Live Log Space đặt nút Sources. Nút này SHALL chỉ ghi chữ "Terminal", SHALL NOT ghi lệnh hay trạng thái. Nút Sources SHALL chỉ xuất hiện bên cạnh nó khi Log Space đã có ít nhất một Local Live File. Nhấn nút Terminal SHALL mở bảng Log Terminal khi bảng đang thu gọn, và thu bảng lại khi bảng đang mở.

#### Scenario: Chưa có file
- **WHEN** người dùng mở một Terminal Log Space chưa thêm file nào
- **THEN** top bar có nút "Terminal" và không có nút Sources

#### Scenario: Đã thêm file
- **WHEN** người dùng thêm `~/app/logs/worker.log` bằng "Add source…"
- **THEN** top bar có cả nút "Terminal" và nút Sources

### Requirement: Bảng Log Terminal nổi và không hiện log
Bảng Log Terminal SHALL thả xuống ngay dưới nút Terminal và nổi trên phần trên của Main View, che các dòng nằm dưới nó. Bảng SHALL NOT kéo đi được, SHALL NOT đổi cỡ bằng cách kéo, SHALL NOT dời vào Bottom View hay mở thành cửa sổ riêng, và ⌘J SHALL NOT ảnh hưởng tới nó. Bảng SHALL có hai cỡ: cỡ thường (khoảng 560 px rộng, bốn hàng) và cỡ phóng to (rộng bằng Main View, cao bằng nửa Main View). Phóng to SHALL chỉ đổi kích thước, SHALL NOT hiện thêm nội dung. Một nút trên bảng, hoặc ⌃⇧`, SHALL đổi giữa hai cỡ, và app SHALL nhớ cỡ đã chọn cho mọi Terminal Log Space. Bảng SHALL chỉ hiện: prompt và ô nhập, trạng thái của lệnh đang chạy, dòng chờ, nút Stop, và các chip đã ghim. Bảng SHALL NOT hiện dòng output nào của lệnh. Prompt SHALL ghi tên của máy này và thư mục hiện tại, SHALL NOT ghi tên Device. Bấm vào Main View hoặc nhấn Esc SHALL NOT thu bảng lại.

#### Scenario: Output vào Main View
- **WHEN** người dùng gõ `npm run dev` và lệnh in 300 dòng
- **THEN** 300 dòng hiện ở Main View, còn bảng chỉ hiện "npm run dev · running · 300 lines" và nút Stop

#### Scenario: Che phần trên, không che dòng mới nhất
- **WHEN** bảng đang mở ở cỡ thường, Main View đang Follow, và có dòng mới
- **THEN** bảng che vài dòng ở phía trên Main View, còn dòng mới nhất ở đáy vẫn thấy

#### Scenario: Phóng to
- **WHEN** người dùng nhấn ⌃⇧`
- **THEN** bảng rộng bằng Main View và cao bằng nửa Main View, với cùng nội dung như ở cỡ thường

#### Scenario: Bấm vào log
- **WHEN** bảng đang mở và người dùng bấm vào một dòng trong Main View
- **THEN** dòng đó được chọn, focus về Main View, và bảng vẫn mở

#### Scenario: Khác Terminal của Device
- **WHEN** người dùng chuyển từ Terminal Log Space sang Live Log Space "api-prod" của Device "prod-2"
- **THEN** "api-prod" có Terminal trong Bottom View với prompt `prod-2 ›`, còn Terminal Log Space không có Terminal nào trong Bottom View

### Requirement: Nút Terminal nhấp nháy khi chương trình chờ nhập
Khi bảng đang thu gọn, có một dòng chờ, và không có output mới trong 1 giây, nút Terminal SHALL nhấp nháy. Nút SHALL ngừng nháy khi bảng được mở ra hoặc khi chương trình in tiếp. Khi hệ điều hành bật giảm chuyển động (Reduce Motion), nút SHALL đổi sang màu cam đứng yên thay vì nháy. Khi lệnh đang chạy bình thường hoặc shell đang rảnh, nút SHALL NOT có dấu hiệu gì.

#### Scenario: Mật khẩu khi bảng thu gọn
- **WHEN** bảng đang thu gọn, và `ssh prod-2` in `Password:` rồi đứng chờ
- **THEN** sau 1 giây nút Terminal nhấp nháy, và mở bảng ra thì nút ngừng nháy

#### Scenario: Reduce Motion
- **WHEN** Reduce Motion đang bật và chương trình chờ nhập trong lúc bảng thu gọn
- **THEN** nút Terminal có màu cam và không nháy

### Requirement: Tên của Terminal Log Space
Tên trên sidebar và trên tab SHALL là lệnh đang chạy, và SHALL đổi khi một lệnh khác bắt đầu. Khi shell rảnh, tên SHALL giữ là lệnh cuối cùng. Một Terminal Log Space chưa chạy lệnh nào SHALL tên là "Terminal". Người dùng SHALL đổi tên được, và tên đặt bằng tay SHALL NOT bị app đổi nữa.

#### Scenario: Đổi lệnh
- **WHEN** người dùng chạy `docker logs -f api`, nhấn ⌃C, rồi chạy `docker logs -f worker`
- **THEN** tên trên sidebar đổi từ "docker logs -f api" sang "docker logs -f worker"

#### Scenario: Tên đặt tay
- **WHEN** người dùng đổi tên thành "Backend" rồi chạy một lệnh khác
- **THEN** tên vẫn là "Backend"

### Requirement: Dòng chờ hiện ở Log Terminal
Phần output sau ký tự xuống dòng cuối cùng (dòng chờ) SHALL hiện ở bảng Log Terminal và SHALL NOT là một dòng log. Dòng chờ SHALL thành dòng log khi ký tự xuống dòng của nó tới, hoặc khi lệnh kết thúc.

#### Scenario: Câu hỏi mật khẩu
- **WHEN** lệnh in `Password:` mà không xuống dòng
- **THEN** bảng Log Terminal hiện `Password:`, và Main View chưa có dòng `Password:`

#### Scenario: Câu hỏi được trả lời
- **WHEN** lệnh in `Continue? (y/n)`, người dùng gõ `y`, và lệnh in xuống dòng
- **THEN** `Continue? (y/n)` thành một dòng log và không còn là dòng chờ

### Requirement: Hai chế độ nhập
Khi shell đang ở prompt, ô nhập của bảng SHALL là ô sửa dòng của app, dùng chung thành phần với ô nhập của Terminal của Device: gõ, di chuyển con trỏ, ↑ ↓ gọi lại lịch sử, Tab hoàn thành tên lệnh, alias và file bằng cách hỏi chính shell (như Terminal của Device), và Enter gửi cả dòng cho shell. Khi một lệnh đang chạy và Log Terminal có focus, mỗi phím SHALL được gửi thẳng vào tiến trình qua pty, như terminal gửi: chữ, Enter, Backspace, phím mũi tên, ⌃C, ⌃D. Esc, các phím tắt có ⌘ và ⌃` SHALL vẫn thuộc về app. ⌃Z SHALL bị từ chối, kèm ghi chú rằng không có job control. Phím gõ trong lúc lệnh đang chạy SHALL NOT được lưu ở bất kỳ đâu, kể cả trong lịch sử.

#### Scenario: Hot reload
- **WHEN** `flutter run` đang chạy, Log Terminal có focus, và người dùng nhấn `r`
- **THEN** tiến trình nhận `r` mà không cần Enter

#### Scenario: Mật khẩu không được lưu
- **WHEN** người dùng gõ mật khẩu sau `Password:` rồi nhấn ↑ sau khi lệnh kết thúc
- **THEN** ↑ gọi lại dòng lệnh, không phải mật khẩu

#### Scenario: Esc
- **WHEN** lệnh đang chạy, Log Terminal có focus, và người dùng nhấn Esc
- **THEN** focus về Main View, và tiến trình không nhận phím Esc

### Requirement: Focus và phím một chữ
Trong một Terminal Log Space, ⌃` SHALL: mở bảng và đặt focus vào ô nhập khi bảng đang thu gọn; đặt focus vào ô nhập khi bảng đang mở mà focus ở chỗ khác; thu bảng lại khi ô nhập đang có focus. Esc SHALL trả focus về Main View và để bảng mở. Một ô nhập có focus SHALL được tính là ô nhập văn bản: phím tắt một chữ của Keymap SHALL NOT chạy khi nó có focus.

#### Scenario: ⌃` hai lần
- **WHEN** bảng đang thu gọn và người dùng nhấn ⌃` rồi nhấn ⌃` lần nữa
- **THEN** lần đầu bảng mở và ô nhập có focus, lần sau bảng thu lại

#### Scenario: r trong Main View
- **WHEN** `flutter run` đang chạy và focus ở Main View, người dùng nhấn `r`
- **THEN** app nhảy tới Break kế tiếp, và tiến trình không nhận `r`

#### Scenario: r trong Log Terminal
- **WHEN** người dùng nhấn ⌃` rồi nhấn `r`
- **THEN** tiến trình nhận `r`, và Main View không đổi

### Requirement: Mỗi Terminal Log Space một shell trong pty
Mỗi Terminal Log Space SHALL có đúng một shell của người dùng, chạy trong một pty trên máy này, ở dạng login shell tương tác. Trên macOS và Linux đó là `$SHELL`. Trên Windows đó là `pwsh`, hoặc Windows PowerShell 5.1 khi không có `pwsh`. Shell SHALL giữ thư mục, biến môi trường và alias từ lệnh này sang lệnh sau. Chiều rộng của pty SHALL theo chiều rộng của bảng ở cỡ đang dùng. Chương trình SHALL được chạy với các tệp khởi động của người dùng, và app SHALL NOT sửa các tệp đó.

#### Scenario: Giữ thư mục
- **WHEN** người dùng gõ `cd services/api` rồi `npm run dev`
- **THEN** `npm run dev` chạy trong `~/app/services/api`, và prompt ghi `This Mac ~/app/services/api ›`

#### Scenario: PATH của người dùng
- **WHEN** app được mở từ Dock, và `node` chỉ có trong PATH do `.zshrc` đặt
- **THEN** `node --version` chạy được trong Log Terminal

### Requirement: Chỉ output vào log
App SHALL dùng các mốc OSC 133 (A: bắt đầu prompt, B: bắt đầu dòng lệnh, C: bắt đầu output, D: kết thúc kèm exit code) để chỉ đưa output của lệnh vào Log Space. Prompt, dòng lệnh shell vang lại, và mọi thứ ngoài khoảng C…D SHALL NOT thành dòng log. Trong output, mã ANSI (CSI, OSC, DCS, ESC) SHALL bị bỏ. Một dòng bị viết đè bằng `\r` SHALL chỉ giữ dạng cuối cùng. Backspace SHALL xoá một ký tự. UTF-8 không hợp lệ SHALL được thay như khi đọc file.

#### Scenario: Không có prompt trong log
- **WHEN** người dùng chạy `echo hi` trong zsh
- **THEN** Main View có đúng một dòng `hi`, không có prompt và không có dòng `echo hi`

#### Scenario: Thanh tiến trình
- **WHEN** lệnh in `10%\r50%\r100%\n`
- **THEN** Main View có đúng một dòng `100%`

#### Scenario: Màu
- **WHEN** lệnh in `\e[31mERROR\e[0m db timeout`
- **THEN** dòng log là `ERROR db timeout`

### Requirement: Shell không có mốc lệnh
Khi không thấy mốc OSC 133 nào trong 2 giây sau prompt đầu tiên, mỗi dòng SHALL chạy riêng dưới dạng `<shell> -c '<dòng>'` trong một pty riêng, ở thư mục của lệnh `cd` cuối cùng mà app thấy. Log Terminal SHALL báo một lần: "Your shell gives no command marks: each line runs on its own; `cd` is kept, `export` and aliases are not." Output, exit code và Run SHALL lấy từ chính tiến trình đó.

#### Scenario: bash 3.2 của macOS
- **WHEN** shell của người dùng là `/bin/bash` 3.2 và người dùng chạy `cd api` rồi `ls`
- **THEN** Log Terminal báo một lần, và `ls` chạy trong `api`, với output trong Main View và không có prompt

### Requirement: Chương trình toàn màn hình không được ghi
Khi output bật màn hình phụ (`CSI ? 1049 h`, `CSI ? 1047 h` hoặc `CSI ? 47 h`), app SHALL ngừng ghi output vào log cho tới khi gặp lệnh tắt tương ứng (`l`). Trong thời gian đó, bảng Log Terminal SHALL ghi "Full-screen program: use your own terminal · ⌃C or q to leave", và phím SHALL vẫn được gửi vào tiến trình.

#### Scenario: htop
- **WHEN** người dùng chạy `htop`
- **THEN** Main View không có dòng nào của htop, Log Terminal hiện ghi chú, và nhấn `q` thoát htop

### Requirement: Mỗi lệnh là một Run
Mỗi lệnh, tính từ mốc C tới mốc D, SHALL là một Run và SHALL bắt đầu một Generation mới, với số dòng bắt đầu lại từ 1. Trước dòng đầu của nó SHALL có Break "▶ <dòng lệnh> · <thư mục>". Khi lệnh kết thúc SHALL có Break ghi exit: "exit 0", "exit <n>", hoặc "stopped · exit <n>" khi ⌃C hay Stop của người dùng làm nó dừng. Lệnh không có output SHALL vẫn có cả hai Break. Lệnh sau SHALL nối tiếp bên dưới lệnh trước.

#### Scenario: Đổi service
- **WHEN** người dùng chạy `docker logs -f api`, nhấn ⌃C, rồi chạy `docker logs -f worker`
- **THEN** Main View vẫn giữ mọi dòng của `api`, sau đó là Break "stopped · exit 130", Break "▶ docker logs -f worker · ~/app", rồi tới các dòng của `worker`, với số dòng bắt đầu từ 1

### Requirement: Thời gian của dòng
Mỗi dòng SHALL nhận Arrival Time tại lúc dòng được hoàn tất. Quyết định này SHALL được đưa ra một lần cho mỗi Generation, ở lô đầu tiên của nó: một Generation có lô đầu chứa timestamp nhận ra được SHALL giữ timestamp đó, và một dòng không có timestamp trong Generation đó SHALL là Continuation Line. Row Order mặc định SHALL là Received.

#### Scenario: docker có timestamp
- **WHEN** người dùng chạy `docker logs -f --timestamps api`
- **THEN** các dòng dùng thời gian Docker ghi, không phải Arrival Time

#### Scenario: print không có thời gian
- **WHEN** người dùng chạy `python -u script.py`, và script chỉ có `print`
- **THEN** mỗi dòng có Arrival Time, hiện mờ và nghiêng trong cột TIMESTAMP

### Requirement: Dừng không xoá, chỉ Clear mới xoá
⌃C và nút Stop SHALL NOT xoá dòng nào. Nút Stop SHALL gửi ⌃C. Nếu sau 2 giây lệnh vẫn chạy, app SHALL giết nhóm tiến trình đang ở foreground (Unix), hoặc Job Object của shell (Windows), rồi khởi động lại shell ở cùng thư mục và báo trong Log Terminal. Clear SHALL xoá mọi dòng và Break của Terminal Log Space, không đụng tới shell hay lệnh đang chạy, và ⌘Z SHALL đưa chúng lại.

#### Scenario: Ctrl+C giữ log
- **WHEN** `npm run dev` đã in 500 dòng và người dùng nhấn ⌃C
- **THEN** 500 dòng vẫn còn, và có thêm Break "stopped · exit 130"

#### Scenario: Lệnh không chịu dừng
- **WHEN** một lệnh bỏ qua ⌃C quá 2 giây sau khi nhấn Stop
- **THEN** app giết nó, shell chạy lại ở cùng thư mục, và Log Terminal báo việc đó

#### Scenario: Clear và Undo
- **WHEN** người dùng chọn Clear rồi nhấn ⌘Z
- **THEN** các dòng mất đi rồi quay lại, và lệnh đang chạy vẫn tiếp tục ghi dòng mới

### Requirement: Dòng lưu trên đĩa, chỉ trong lần chạy này của app
Dòng của Terminal Log Space SHALL được ghi vào một tệp cache trong thư mục dữ liệu của app. Số dòng SHALL bị giới hạn bởi Live Window. Khi vượt giới hạn, những Run cũ nhất SHALL bị bỏ trước, bỏ nguyên cả Run. Cache SHALL chỉ tồn tại trong lần chạy này của app: thoát app SHALL xoá nó, và khi khởi động app SHALL xoá mọi cache còn sót lại sau một lần app bị crash. Xoá Log Space hoặc Clear SHALL xoá cache.

#### Scenario: Mở lại app
- **WHEN** người dùng thoát app khi `npm run dev` đang chạy rồi mở app lại
- **THEN** Terminal Log Space vẫn còn nhưng không có dòng nào, và bảng Log Terminal ghi "Shell stopped · Enter to start"

### Requirement: Lịch sử và lệnh ghim
Mỗi Terminal Log Space SHALL giữ 100 dòng lệnh mới nhất được gõ khi shell ở prompt, gọi lại bằng ↑ ↓. Lịch sử này SHALL chỉ có trong lần chạy này của app và SHALL NOT được ghi ra file. Một dòng SHALL ghim được thành chip trên bảng; nhấn chip thì app gõ dòng đó và nhấn Enter. Chip đã ghim SHALL được giữ cùng Log Space qua các lần khởi động lại. Terminal Command SHALL NOT chạy trong Log Terminal, và lệnh trong `.logviewer/commands.toml` của một Project SHALL NOT chạy trên máy này.

#### Scenario: Chip
- **WHEN** người dùng ghim `docker logs -f api` rồi nhấn vào chip
- **THEN** lệnh chạy như khi được gõ vào

#### Scenario: Gõ một Terminal Command
- **WHEN** người dùng gõ `/launch home` trong Log Terminal
- **THEN** dòng được gửi cho shell như mọi dòng khác, không chạy Terminal Command nào

### Requirement: Không có gì tự chạy
Khi được tạo, Terminal Log Space SHALL khởi động shell. Khi app mở lại, hoặc khi Log Space được mở lại, shell SHALL NOT tự khởi động, và lệnh nào cũng SHALL NOT tự chạy. bảng Log Terminal SHALL ghi "Shell stopped · Enter to start". Lần nhấn Enter đầu tiên SHALL khởi động shell và chạy dòng đã gõ.

#### Scenario: Mở app
- **WHEN** app mở lại với một Terminal Log Space mà lần trước đang chạy `npm run dev`
- **THEN** không tiến trình nào được khởi động cho tới khi người dùng nhấn Enter trong Log Terminal

### Requirement: Vòng đời khi rời tab, đóng tab và thoát app
Khi có một lệnh đang chạy, Terminal Log Space SHALL đọc liên tục chừng nào còn một tab của nó đang mở, SHALL NOT bị Warm hay Dormant, và SHALL hiện dấu Watch kèm tooltip giải thích lý do. Khi shell đang rảnh, tab SHALL theo rule 44; khi tab thành Dormant, shell SHALL kết thúc và thư mục của nó SHALL được nhớ cho lần khởi động sau. Đóng tab cuối của Terminal Log Space hoặc thoát app SHALL dừng ngay shell và lệnh đang chạy, SHALL NOT hỏi. Khi dừng, app SHALL dừng cả nhóm tiến trình (Unix) hoặc Job Object (Windows).

#### Scenario: Rời tab
- **WHEN** `docker logs -f api` đang chạy và người dùng chuyển sang tab khác
- **THEN** dòng mới vẫn được ghi, và tab có dấu Watch

#### Scenario: Đóng tab
- **WHEN** người dùng đóng tab cuối của Terminal Log Space khi `npm run dev` đang chạy
- **THEN** tab đóng mà không hỏi, và `npm run dev` cùng các tiến trình nó sinh ra đều dừng

#### Scenario: Thoát app
- **WHEN** người dùng thoát app khi `docker logs -f api` đang chạy
- **THEN** app thoát mà không hỏi, và tiến trình `docker logs` dừng

### Requirement: Agent không chạm vào Log Terminal
Agent có quyền đọc SHALL đọc được dòng của Terminal Log Space. Không mức quyền nào SHALL cho agent tạo Terminal Log Space, gõ vào Log Terminal, chạy, chạy lại hay dừng lệnh của nó, hoặc đọc lịch sử của nó. Một test SHALL thất bại nếu có một Command chạm tới Log Terminal được đăng ký cho MCP server.

#### Scenario: Agent có Allow control
- **WHEN** một agent có "Allow control" và gọi `list_commands`
- **THEN** danh sách không có lệnh nào tạo hay điều khiển Log Terminal

### Requirement: Gợi ý lưu SSH Device
Khi một dòng lệnh bắt đầu bằng `ssh` và nêu một host mà chưa Device đã lưu nào có, bảng SHALL gợi ý "Save <host> as an SSH Device" bằng một chip nhỏ, một lần cho mỗi host trong mỗi Log Space. Gợi ý này SHALL mở Add Device với host, user và port lấy từ dòng lệnh và từ `~/.ssh/config`, và SHALL chỉ lưu khi người dùng đồng ý.

#### Scenario: ssh lần đầu
- **WHEN** người dùng chạy `ssh deploy@prod-2 tail -F /var/log/api/app.log`, và chưa có Device nào cho `prod-2`
- **THEN** bảng hiện chip gợi ý "Save prod-2 as an SSH Device", và nhấn vào thì mở Add Device với user `deploy` và host `prod-2`

### Requirement: Terminal Log Space theo dõi thêm file local
"Add source…" trên một Terminal Log Space SHALL cho thêm file của máy này với Follow bật, như mọi Live Log Space của máy này. Dòng của các file đó và các Run của Log Terminal SHALL nằm trên cùng một timeline, theo Row Order của Log Space. Mỗi Terminal Log Space SHALL có đúng một Log Terminal. "Terminal…" SHALL luôn tạo một Log Space mới, và SHALL NOT thêm Log Terminal vào một Live Log Space đã có.

#### Scenario: Thêm file log của app
- **WHEN** Log Terminal đang chạy `npm run dev`, và người dùng thêm `~/app/logs/worker.log` bằng "Add source…"
- **THEN** dòng của `worker.log` và dòng của `npm run dev` hiện trên cùng một timeline, và Sources liệt kê cả hai
