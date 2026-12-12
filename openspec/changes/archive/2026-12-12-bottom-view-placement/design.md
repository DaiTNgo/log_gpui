## Context

`bottom.rs`:

- `Place { Tab, Split, Float, Window }`, một giá trị cho mỗi loại phần (`KINDS`: Focus, Bookmarks, Terminal, Inspector), giữ trong `Layout.places: [Place; 4]`.
- Nhiều nhất một phần ở `Split` tại một lúc: đặt phần mới vào `Split` đưa phần cũ về `Tab`.
- `Layout` (chỗ đặt, nhóm đang mở, `shown`, kích thước) lưu ở `bottom_view.tsv`, cho cả app. `w.focus_open` là hiện/ẩn.
- Header của nhóm có các nút: + , "Split right", "Dock: float or open in a new window" (menu Float / Open in new window), Copy, ⋯. Inspector và Terminal có "Move the Inspector / Terminal" và tay nắm kéo "Drag to move it"; thả ngoài vùng sáng thì nổi ("Drop here to float the …").
- Command Palette có tám lệnh "Move Inspector/Terminal to a Tab / Split Right / Floating / a New Window".
- `open_on(w, k)` mở Bottom View ở phần `k` (⌘I, ⌃`); `toggle(w)` là ⌘J.

Spec `inspector` ghi bốn chỗ đặt và kéo thả để nổi; spec `bookmark` ghi "nhiều nhất một phần split bên phải".

Người dùng đã chốt: bỏ Float; một icon maximize sổ ra các mục Left, Right, mở trong cửa sổ mới; Left và Right là bên trong Bottom View; Bottom View mặc định ẩn, tự mở ở Search hoặc Filter đầu tiên, bật tắt được bất cứ lúc nào.

## Goals / Non-Goals

**Goals:**

- Một chỗ duy nhất để đổi vị trí của một phần.
- Ba chỗ đặt dễ hình dung: trong hàng tab, một bên của Bottom View, hoặc cửa sổ riêng.
- Mở file là thấy log trọn màn hình.

**Non-Goals:**

- Không có hai phần split cùng lúc.
- Không đổi cách cửa sổ riêng hoạt động (chip đưa về, theo dòng hiện tại).
- Không đổi kích thước và tay kéo đổi cỡ.

## Decisions

### 1. `Place { Tab, Left, Right, Window }`

Bỏ `Float`; `Split` thành `Right`; thêm `Left`. Giữ ràng buộc hiện có: nhiều nhất một phần ở Left hoặc Right tại một lúc. Đặt một phần vào Left hay Right đưa phần đang split (nếu có) về Tab. Phần split cao bằng Bottom View; nhóm tab đang mở chiếm bên còn lại.

Cân nhắc khác: cho một phần ở Left và một phần ở Right cùng lúc (ba cột). Loại ở bản này: Bottom View thường thấp và hẹp, ba cột khó đọc; thêm sau được mà không đổi mô hình.

### 2. Một icon chỗ đặt, chỉ mở menu

Icon hình maximize ở header của nhóm đang mở, và ở header của phần đang split. Bấm mở menu với dấu tích ở chỗ đang dùng:

- Left
- Right
- Open in new window
- Back to tab (chỉ khi phần không ở Tab)

Icon không phóng to gì. Hai nút cũ ("Split right", "Dock") bị bỏ. Menu chuột phải trên tab có cùng các mục.

Với Focus Tab và Bookmarks (có nhiều tab trong nhóm), menu tác động lên tab đang mở của nhóm, như "Split right" hiện nay.

### 3. Kéo thả không còn làm nổi

Tay nắm kéo của Inspector và Terminal vẫn dùng được để thả vào vùng tab, vùng Left hay vùng Right của Bottom View. Thả ra ngoài các vùng đó thì phần ở lại chỗ cũ. Bỏ vùng "Drop here to float".

### 4. Lệnh trong Command Palette

Với Inspector và Terminal: "Move … to a Tab", "Move … to the Left", "Move … to the Right", "Move … to a New Window". Bỏ "to Floating"; "to Split Right" đổi thành "to the Right". Id lệnh `bottom_view.*_split` giữ lại cho Right để Shortcut người dùng đã gán không mất; `*_float` bị bỏ khỏi Keymap.

### 5. Đọc `bottom_view.tsv` cũ

`split` đọc thành Right; `float` đọc thành Tab. Lần ghi kế tiếp dùng khoá mới.

### 6. Hiện/ẩn theo từng lần mở Log Space

`shown` không còn lưu cho cả app. Mỗi Log Space, mỗi lần mở, bắt đầu ẩn. Trạng thái hiện/ẩn và cờ "đã tự mở" sống trong phiên của Log Space: chuyển tab Log Space qua lại giữ nguyên; đóng rồi mở lại, hoặc mở lại app, thì ẩn.

Tự mở xảy ra khi, trong lần mở đó, lần đầu tiên: Search của Log Space từ rỗng thành khác rỗng, hoặc người dùng thêm một điều kiện Filter. Filter được khôi phục từ lần trước không tính (người dùng chưa làm gì). Sau lần tự mở, hoặc sau khi người dùng tự bật rồi tắt, cờ được đặt và không tự mở nữa.

Nút ẩn (▾) ở cuối hàng tab bị bỏ: bật tắt chỉ còn ⌘J và nút ở status bar, theo nguyên tắc một việc một chỗ.

Các lệnh mở một phần cụ thể vẫn mở Bottom View như cũ: ⌘I (Inspector), ⌃` (Terminal), "New Focus Tab".

Phần đang ở cửa sổ riêng không bị ảnh hưởng bởi việc ẩn: cửa sổ đó vẫn mở.

Kích thước Bottom View và chỗ đặt các phần vẫn lưu cho cả app.

## Risks / Trade-offs

- [Người đang dùng Inspector nổi mất chỗ đó] → Chuyển về tab; cửa sổ riêng thay thế được, và không đè lên log.
- [Bottom View ẩn làm người mới không biết nó có] → Nút ở status bar luôn hiện; Search đầu tiên tự mở nó.
- [Tự mở khi đang gõ Search làm Main View co lại đột ngột] → Chỉ xảy ra một lần mỗi lần mở Log Space; người dùng ẩn lại bằng ⌘J và nó ở yên.
- [Live Log Space: Terminal nằm trong Bottom View đang ẩn] → ⌃` mở nó; nút status bar ghi rõ các phần.
- [Icon maximize khiến người dùng tưởng là phóng to] → Tooltip ghi "Move: left, right, new window"; đây là lựa chọn của người dùng về hình icon.

## Open Questions

- Khi một phần ở Left, nhóm tab đang mở nằm bên phải: tỉ lệ mặc định 50/50 như Split right hiện nay, hay nhớ riêng cho từng bên? Đề xuất: dùng chung một tỉ lệ đã nhớ.
