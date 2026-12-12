## Context

Dock Log Spaces có một menu cho mỗi dòng (Log Space hoặc file), mở bằng chuột phải (`left_dock.rs`, `on_context_menu`) hoặc nút ⋯ "Log Space actions" ở đầu dock. Cả hai gọi `Ws::popup_actions(Target)`, lấy danh sách từ `Ws::menu_items` (`actions.rs`). Với Live Log Space, `menu_items` nhường cho `live::ui::menu_items`.

Hiện tại:

- Menu Live mở đầu bằng Pause/Resume, Clear, Load more. Cả ba đã có nút riêng: `live::ui::top_buttons` (Pause, Clear ở thanh trên) và `load_more_button` (trong view), cộng lệnh trong Command Palette.
- Menu Static không có cách thêm file; muốn thêm phải mở Open Files (⌘O) rồi tự chọn đích trong câu "Open … in …".
- Kết nối lại chỉ có ở nút "Retry now" trên Break "connection lost" của tab đang mở (`live::retry` → `on_shown`).
- Từ một Live Log Space không có lối sang tab Device của nó.

Người dùng đã chốt: bỏ Pause/Resume, Clear, Load more khỏi menu; giữ Reconnect và Open Device; thêm Add files…; không thêm Open/Close, Show only this file, Reload.

## Goals / Non-Goals

**Goals:**

- Menu chỉ chứa việc thuộc về Log Space hay file, không lặp nút của thanh trên.
- Ba mục mới chạy đúng trên Log Space của dòng được bấm, kể cả khi dòng đó không phải tab đang mở.
- Menu ⋯ và menu chuột phải vẫn sinh từ một hàm, nên luôn giống nhau.

**Non-Goals:**

- Không đổi thanh trên, Break, status bar hay Command Palette.
- Không đổi Open Files ngoài việc nhận một đích chọn sẵn.
- Không thêm "Sort files by" vào `log_nsh` (spec đã có, chưa làm ở đây).
- Không đụng menu của Device, dòng log, vùng chọn.

## Decisions

### 1. Bỏ ba mục, không làm mờ

Pause/Resume, Clear và Load more bị xoá hẳn khỏi `live::ui::menu_items`. Spec `log-space` đã quy định mục không áp dụng thì bỏ hẳn chứ không hiện mờ; ở đây lý do là trùng lặp, không phải không áp dụng, nhưng cách xử lý giống nhau.

Cân nhắc khác: giữ Pause/Clear trong menu để thao tác trên Log Space không mở. Bỏ, vì `toggle_pause` và `clear` vốn chỉ tác động Log Space đang hiện (`on_shown`), nên mục trong menu của một dòng khác đang làm sai đối tượng.

### 2. "Add files…" dùng lại Open Files với đích chọn sẵn

`Ws::open_picker()` đặt lại `pk_into` về `None`. "Add files…" gọi `open_picker()` rồi đặt `pk_into = Some(id)`, giống cách `live::follow_other` đặt `live.pk.into`. Người dùng thấy câu "Open … in <tên Log Space>" và vẫn đổi được đích.

Chỉ có trên `Target::Space` của Static Log Space (kể cả Log Space một file, vốn vẽ thành một dòng). Không có trên dòng file của Log Space nhiều file: thêm file là việc của Log Space.

Cân nhắc khác: mở thẳng hộp chọn file của hệ điều hành. Bỏ, vì Open Files đã có kiểm tra "Not a text file", archive và Recent Paths; đi vòng qua nó sẽ có hai đường thêm file.

### 3. Live không có "Add files…", vẫn dùng "Follow other files…"

Live Log Space thêm nguồn bằng "Follow other files…" (đã có). Spec `log-space` đang ghi "Add files…", "Add remote files…", "Add remote command…" cho Live; `log_nsh` chỉ có một mục vì picker của Device đã gộp file và lệnh. Delta spec sửa Scenario cho khớp thực tế.

### 4. "Reconnect" theo id, chỉ hiện khi có file mất kết nối

`Info.files[i].lost` đã cho biết file nào đang chờ kết nối lại. Mục "Reconnect" có khi `info.files.iter().any(|f| f.lost.is_some())`. Thêm `live::retry_space(w, id)` gửi `SourceCommand::Reconnect` cho các file đang mất của Log Space `id`; `live::retry(w)` (nút "Retry now") gọi nó với Log Space đang hiện.

Tên "Reconnect" thay vì "Retry now": trên Break, "Retry now" đứng cạnh câu "trying again in N s" nên rõ nghĩa; trong menu không có ngữ cảnh đó.

Cân nhắc khác: luôn hiện Reconnect. Bỏ, vì khi đang kết nối nó không làm gì, trái quy tắc "không áp dụng thì bỏ hẳn".

### 5. "Open Device" gọi `devices::open`

Device của Live Log Space là `info.files.first().device` (một Live Log Space chỉ đọc từ một nơi). Mục có khi tên đó không rỗng và Device còn trong danh sách (`w.dev.get`). Hành động là `devices::open(w, name)`: mở tab Device ở Shell và kết nối nếu đang tắt, đúng như double click trong dock Devices.

Live Log Space chỉ có file local không có mục này.

### 6. Thứ tự và dấu ngăn

Menu Live, trên xuống:

1. Follow other files…, Reconnect, Open Device
2. — Download | Save output as .log… | Download remote files…, Open in new Log Space, Copy path | Copy command
3. — Rename…, Remove from Log Space | Remove Log Space…

Menu Static, trên xuống:

1. Add files… (chỉ dòng Log Space)
2. — Open in new Log Space, Extract this file…, Reveal in Finder, Copy path, Log Format…
3. — Rename…, Remove from Log Space | Remove Log Space…

Dấu ngăn chỉ vẽ khi nhóm phía trên có ít nhất một mục (cách `Item.sep` đang làm).

## Risks / Trade-offs

- [Người quen dùng Pause/Clear từ menu ⋯ sẽ không thấy nữa] → Nút vẫn ở thanh trên, ngay cạnh; Command Palette vẫn có lệnh.
- ["Add files…" trên Log Space đang đóng] → Open Files với đích chọn sẵn mở Log Space đó khi thêm xong; kiểm tra rằng hành vi "a closed space stays closed" của Open Files không chặn trường hợp người dùng chủ động chọn đích từ menu.
- [Device đã bị xoá] → "Open Device" không hiện; "Reconnect" vẫn hiện nếu file còn trạng thái mất kết nối, và thất bại như "Retry now" hiện nay.
- [Test đang so danh sách mục chính xác] → Sửa danh sách mong đợi trong `spaces_sidebar.rs` và `live.rs` cùng lúc với code.

## Open Questions

- "Follow other files…" đang chạy trên Log Space đang hiện (`shown(w)`), không phải dòng được bấm. Change này làm Reconnect và Open Device theo id; có nên sửa luôn "Follow other files…" theo id trong cùng change không? Đề xuất: có, vì cùng một hàm và cùng một lỗi đối tượng.
