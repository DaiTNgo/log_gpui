## Context

Export của Bookmarks Tab ([marks.rs](crates/log_nsh/src/marks.rs) `export_bookmarks`) chọn nội dung theo đuôi file: `.md` đi qua `bookmarks_markdown_in`, mọi đuôi khác chỉ ghi `lines_text_in` (dòng thô, không note). Tên mặc định là `<space>-bookmarks.log`, nên đường mặc định là đường mất note. Bản Markdown đặt note vào dòng heading và không có màu.

Màu của một dòng trên thẻ do `Ws::paint_of(row, line)` tính ra, là `Vec<(Range<usize>, u32)>` (khoảng ký tự và màu). `card_line` ([bookmarks.rs](crates/log_nsh/src/bookmarks.rs)) dùng nó qua `marks::painted`. Kích thước dùng các hằng số trong `kit.rs` (`BTN_XS` = 20, `font::MONO` = 12, `font::CAP` = 11) và màu `pal::*`.

`nsh-core` 0.9.0 không có API chụp một view, nhưng `Painter::render(size, RenderOptions { scale })` vẽ một canvas ra PNG ngoài màn hình, bất đồng bộ. `canvas_render` bật trên macOS, Windows (Direct2D + WIC) và Linux. Giới hạn: 16.384 px một cạnh, 64 triệu pixel, timeout 30 giây. Painter có `fill_text`, `font`, `round_rect`, `clip`, `measure_text`.

Người dùng chạy trên Windows 11 Cloud PC không GPU, nên bộ vẽ phải chạy được trên WARP.

## Goals / Non-Goals

**Goals:**
- Một lần Export cho ra `<tên>.md` có đủ ghi chú, vị trí, giờ, Δt, log đủ text, và `<tên>-N.png` giống thẻ trên UI.
- Màu và highlight trên ảnh có cùng nguồn với UI (`paint_of`), để không lệch khi đổi cách tô.
- Không thêm crate.

**Non-Goals:**
- Không xuất PDF, SVG hay HTML.
- Không chụp pixel của cửa sổ; ảnh được vẽ lại từ dữ liệu.
- Không đổi cách thẻ hiển thị trên UI.
- Không xuất theme tối; ảnh theo palette đang dùng (hiện chỉ có nền sáng).
- Không có "Copy as image" lên clipboard trong change này.

## Decisions

**1. Export là một bộ hai file, không đoán theo đuôi.** Hộp thoại lưu hỏi tên gốc một lần; app ghi `<tên>.md` và `<tên>-1.png`. Nếu người dùng gõ sẵn đuôi `.md` hoặc `.png`, app bỏ đuôi và dùng phần còn lại làm tên gốc. Tên mặc định đổi từ `.log` sang `<space>-bookmarks`. Lựa chọn khác: giữ đuôi quyết định định dạng (bỏ, vì chính nó gây lỗi hiện tại); hộp chọn loại file (bỏ, vì cả hai file luôn cần đi cùng nhau).

**2. Ảnh là danh sách vẽ lại bằng `Painter`, không phải chụp.** Một module vẽ ảnh nhận cùng dữ liệu với thẻ (danh sách Bookmark, `paint_of`, `range_of`, `card_time`, các hằng số) và phát ra các lệnh Painter. Lựa chọn khác: tự ghép SVG rồi rasterize (bỏ: phải tự đo chữ và thêm crate); chụp cửa sổ bằng driver của `nsh-testing` (bỏ: chỉ có trong test, và chỉ chụp phần đang thấy, không chụp được thẻ nằm ngoài khung).

**3. Chia sẻ dữ liệu bố cục, không chia sẻ View.** UI dựng `View`, Painter vẽ lệnh canvas, hai thứ không dùng chung cây phần tử. Phần dùng chung là: `paint_of`, `range_of`, `card_time`, thứ tự dòng và hàng "⋯" (hiện nằm trong hàm tạo `Part` của `bookmarks.rs`), các hằng số kích thước, `pal::*`. Hàm tạo danh sách hàng của thẻ phải tách khỏi việc dựng `View` để cả hai dùng. Phần layout (vị trí đầu thẻ, ô note, số dòng, khoảng cách) viết hai lần.

**4. Giữ ảnh khớp UI bằng test.** Test dựng cùng một danh sách Bookmark, lấy text mà UI hiện (`app.screen().texts()`) và text mà bộ vẽ ảnh đã ghi, rồi so khớp theo thứ tự, gồm cả "…" và "no longer held". Ngoài ra khẳng định số hàng và thứ tự thẻ. Đây là lưới an toàn cho rủi ro layout viết hai lần.

**5. Dòng dài cắt "…" như UI.** Ảnh cắt dòng ở bề rộng của ảnh, đúng như `truncate()` trên thẻ. Text đủ nằm ở file Markdown. Bề rộng ảnh là cố định `PICTURE_W` = 960 pt, không theo bề rộng Bookmarks Tab lúc bấm Export: tab có thể chỉ rộng 260 pt khi chia đôi Bottom View, khi đó đầu thẻ hai hàng và dòng log bị cắt ở khoảng 30 ký tự, ảnh vô dụng với người đọc. Lựa chọn khác: xuống dòng trong ảnh (bỏ theo quyết định của người dùng: ảnh phải y như UI).

**6. Ảnh bỏ nút tương tác, giữ mọi thứ còn lại.** Không vẽ ×, "+ Add lines", "↑ More above", "↓ More below", viền Target Bookmark, hover. Vẽ: số thứ tự, note, file và khoảng dòng, giờ và Δt, các dòng có số dòng và màu, hàng "⋯" (đóng), hàng "no longer held". Thẻ có ghi chú dài hơn một hàng thì đầu thẻ hai hàng như UI khi hẹp.

**7. Độ phân giải gấp đôi và tách ảnh ở ranh giới thẻ.** Mỗi ảnh vẽ ở `scale = 2.0`. Chiều cao tối đa một ảnh là 8.192 pt (16.384 px). Bộ vẽ gom các thẻ liên tiếp vào một ảnh cho tới khi thẻ kế tiếp làm vượt giới hạn, rồi mở ảnh mới. Một thẻ lớn hơn giới hạn tự nó thành ảnh riêng và bị tách tiếp ở ranh giới dòng, với đầu thẻ lặp lại ở ảnh sau. Tên `-1.png`, `-2.png`... tăng dần.

**8. Markdown mới và dùng chung với "Copy as Markdown".** Cấu trúc:

````
# <Log Space> — Bookmarks
![](<tên>-1.png) ...        (chỉ khi xuất cả bộ)

## Step 1 · <file> : <lo>–<hi> · <giờ> · <Δt>
> **Why these lines matter:** <ghi chú>

```
<số dòng>  <các dòng còn được giữ, đủ text>
```
````

Nhãn bằng tiếng Anh như phần còn lại của giao diện. Dòng không còn được giữ không vào code block. Bookmark chỉ có dòng không còn được giữ vẫn có tiêu đề và ghi chú. Ghi chú nhiều dòng giữ nguyên xuống dòng trong khối trích dẫn. "Copy as Markdown" dùng cùng hàm, bỏ phần ảnh vì clipboard không có file.

**9. Ghi file ngoài luồng UI.** Bố cục ảnh và `Painter::render` chạy trên UI thread (cần bộ đo chữ và Marker của UI); sau đó các PNG và Markdown được ghi cùng một lần gọi `write_off_ui` trên thread của blocking pool. Ảnh được vẽ trước khi ghi, để Markdown chỉ liên kết tới ảnh có thật; ảnh lỗi thì Markdown vẫn được ghi, không có liên kết. Đọc dòng để dựng hàng của ảnh làm trên UI thread (như `card_line` đọc dòng cho thẻ).

## Risks / Trade-offs

- [`Painter::render` chưa chạy trên Cloud PC không GPU (WARP)] → làm một spike chạy thật trước khi viết bộ vẽ đầy đủ; nếu lỗi, Export vẫn ghi Markdown và báo "Could not render the image: <lý do>".
- [Layout hai lần có thể lệch UI] → quyết định 3 và 4: dữ liệu và hằng số dùng chung, test so text.
- [Font trên ảnh khác font trên UI] → dùng đúng `font::MONO` và font đã nạp (`fonts.rs`), đo bằng `measure_text` của engine; kiểm tra bằng mắt ở bước verify.
- [Ảnh rất lớn tốn bộ nhớ: 64 MP là 256 MB RGBA] → giới hạn chiều cao ở quyết định 7 giữ mỗi ảnh dưới 25 MP với bề rộng thường gặp; lỗi `ERR_NSH_QUOTA_EXCEEDED` được báo như lỗi ảnh.
- [Render timeout 30 giây] → báo lỗi ảnh, vẫn giữ file Markdown đã ghi.
- [Ảnh cắt "…" nên người chỉ xem ảnh không thấy đủ dòng dài] → chấp nhận theo quyết định của người dùng; Markdown đi kèm có đủ text.

## Open Questions

- Đã quyết: bề rộng ảnh cố định 960 pt (xem quyết định 5); Bookmark của agent ghi tên agent trong cả ảnh lẫn Markdown.
- Đã kiểm tra trên macOS (2026-12-15, example tạm, đã bỏ): `Painter::render` vẽ 2 thẻ mẫu (Marker, dòng dài cắt "…", "no longer held", "⋯", tên agent, tiếng Việt có dấu, font IBM Plex) thành 1 PNG 122 KB trong 78 ms; kết quả đúng như thiết kế. Cách chạy: example gọi `bookmarks_image::pictures` và `render` trong một component trên `nsh_platform_macos::run_app`, mở bằng Terminal panel.
- Còn chờ: Windows Cloud PC không GPU (WARP), và so từng thẻ của ảnh thật (Export từ app) với tab trên UI (vị trí hàng "⋯", chiều cao nền Marker, ô note rỗng).
