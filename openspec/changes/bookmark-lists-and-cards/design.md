## Context

- `marks::Bookmark { id, space, rows, note, list }`: `list` là số của danh sách Bookmarks trong Bottom View (đầu tiên là 1). Danh sách không có tên riêng; tab ghi "Bookmarks", "Bookmarks 2".
- `bottom.rs`: `list_menu` có các mục chỗ đặt và "Close list" (mờ khi chỉ còn một danh sách), `close_list(w, n)`.
- `bookmarks.rs`: `card` (tay nắm, số, ô ghi chú, "+ Add lines", "Remove bookmark"), `card_line` có hai nút khi rê chuột: "Go to this line in the view" và "Remove this line from the bookmark"; "Show the lines in between".
- Spec `bookmark`: "Bấm một dòng trong thẻ SHALL cuộn view tới dòng đó… thẻ SHALL NOT có nút nhảy riêng"; "Dòng rời khỏi Live Window… SHALL rời khỏi Bookmark; Bookmark không còn dòng nào SHALL biến mất"; Bookmark của Live không giữ qua lần khởi động.
- `time_delta` đã có hàm định dạng khoảng thời gian (từ `line-time-deltas`).

## Goals / Non-Goals

**Goals:**

- Nhiều danh sách dùng được thật: gọi tên, sắp lại, đóng mà không mất gì.
- Thẻ trả lời được "đoạn này dài bao lâu".
- Bằng chứng không tự biến mất ở Live.

**Non-Goals:**

- Không giữ bản sao text của dòng (Bookmark vẫn giữ vị trí).
- Không kéo thả thẻ giữa các danh sách (dùng menu).

## Decisions

### 1. Tên danh sách

Mỗi danh sách có tên tuỳ chọn. Chưa đặt thì tab ghi "Bookmarks" (danh sách 1) hoặc "Bookmarks N". Double click tên tab, hoặc "Rename…" ở menu chuột phải, biến tên thành ô sửa tại chỗ: Enter nhận, Esc huỷ, để rỗng thì về tên mặc định. Tên không cần duy nhất, dài tối đa 40 ký tự. Tên lưu cùng danh sách (nơi `bottom_tabs.tsv` đang lưu các danh sách).

### 2. Move to

Chuột phải lên thẻ mở menu: "Move to ▸" (các danh sách khác theo thứ tự tab, ghi tên), rồi "Remove bookmark". "Move to" không hiện khi Log Space chỉ có một danh sách. Bookmark chuyển sang nằm cuối danh sách đích; Target và "Bookmark dùng gần nhất" không đổi. Undo đưa nó về chỗ cũ.

### 3. Đóng danh sách

"Close list" trên danh sách rỗng: đóng ngay. Trên danh sách còn Bookmark: các Bookmark chuyển xuống cuối danh sách đầu tiên còn lại, giữ thứ tự, rồi danh sách đóng; status bar báo "Moved N bookmarks to <tên>". Undo mở lại danh sách cùng tên và các Bookmark của nó. Danh sách cuối cùng không đóng được (như hiện tại).

Cân nhắc khác: hỏi "xoá hay chuyển". Loại: dự án dùng Undo thay cho hộp hỏi, và chuyển là lựa chọn không mất dữ liệu.

### 4. Δt của thẻ

Dòng phụ: "api.log · lines 240–260 · 10:00:12 · 2.4 s". Δt = timestamp muộn nhất trừ sớm nhất trong các dòng của thẻ còn được giữ, Continuation Line dùng timestamp của Parent Line. Chỉ hiện khi có ít nhất hai dòng có timestamp. Định dạng dùng hàm của `time_delta`, không có dấu "+".

### 5. Click dòng trong thẻ

Bấm vào một dòng của thẻ gọi `w.show_line(row)`: Main View cuộn tới, Inspector đổi theo. Bỏ nút "Go to this line in the view". Kéo để bôi text trong dòng không tính là bấm. Nút "Remove this line from the bookmark" vẫn hiện khi rê chuột.

### 6. Dòng không còn được giữ

Khi một dòng của Bookmark rời Live Window, Bookmark giữ lại vị trí của nó (file, Generation, số dòng) và thẻ vẽ một hàng mờ: số dòng và chữ "no longer held". Hàng đó không bấm được và không có text để chép; Copy, Copy as Markdown và Export bỏ qua nó. Nút bỏ dòng vẫn dùng được. Bookmark không còn dòng nào được giữ vẫn ở lại với ghi chú, cho tới khi người dùng bỏ nó. Dải Level Marker / vạch Bookmark ở Gutter không vẽ cho dòng không còn.

File bị bỏ khỏi Log Space thì dòng của nó vẫn rời Bookmark như cũ (người dùng tự bỏ file). Bookmark của Live vẫn không giữ qua lần khởi động.

Cân nhắc khác: chụp lại text của dòng khi nó sắp rời Live Window. Loại ở bản này: trái nguyên tắc "giữ dòng, không giữ bản sao" và cần nơi lưu riêng; ghi thành Open Question.

### 7. Hành động trên danh sách

Nút Copy giữ nguyên. Nút ⋯ còn "Copy as Markdown" và "Export lines…". Xoá "Open in new tab"; nếu `Ws::open_lines_in_tab` không còn nơi gọi (sau `focus-tab-details`) thì xoá hàm và loại tab tương ứng.

### 8. Dòng trong thẻ

Nguyên văn dòng lưu, không theo `Cols`. Không đổi code; thêm test giữ hành vi.

## Risks / Trade-offs

- [Thẻ toàn hàng "no longer held" trông vô dụng] → Ghi chú và khoảng dòng vẫn là dấu vết của điều đã thấy; người dùng bỏ thẻ bằng một cú bấm.
- [Đổi tên bằng double click đụng với bấm để mở tab] → Bấm một lần mở tab ngay; lần bấm thứ hai trong khoảng double click mới mở ô sửa.
- [Click dòng để tới làm khó bôi text] → Chỉ tính khi nhả chuột tại chỗ, không kéo.

## Open Questions

- Có nên giữ bản sao text của dòng Live khi nó rời Live Window, để Bookmark ở Live vẫn chép được? Cần quyết riêng vì đổi nguyên tắc lưu trữ.
