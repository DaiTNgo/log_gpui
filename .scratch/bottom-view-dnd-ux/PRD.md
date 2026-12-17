# Bottom View drag and drop: UX review (2026-12-17)

Nguồn: video người dùng thử tay sau change `bottom-view-drop-preview` (Screen Recording 2026-12-17 at 08.31.55), so với video tham chiếu (kéo tab trong khung của Claude app, 08.14.10). Người dùng thấy "chưa sử dụng thuận tiện".

## Những gì video cho thấy

1. Kéo icon chỗ đặt của Focus dọc hàng tab: các khung đổi chỗ ngay, nhưng đổi theo từng bước (nhảy), khung đang kéo không đi theo con trỏ.
2. Kéo tiếp xuống thân, vào dải mép trái: lớp phủ "Move here" trùm nửa trái, kể cả hàng tab. Thả ra thì Focus tách sang Left, Bookmarks và Inspector thành hàng tab bên phải. Đúng như báo trước.
3. Trong lúc kéo trên lưới, con trỏ là I-beam (con trỏ chữ), không phải bàn tay đang nắm.
4. Mở Bookmarks (ở hàng tab bên phải), kéo icon chỗ đặt của nó lên thanh tab của island Focus: lớp phủ trùm **cả island Focus** với "Move here". Thả ra thì **cả Bottom View gộp thành một hàng tab** (Focus, Bookmarks, Inspector). Người dùng không đoán được kết quả này từ lớp phủ.

## Vấn đề, xếp theo mức ảnh hưởng

| # | Vấn đề | Vì sao khó dùng |
|---|---|---|
| 01 | Chỉ kéo được bằng icon chỗ đặt: nhỏ (BTN_SM), trông như nút maximize, chỉ hiện ở nhóm đang mở | Phải mở nhóm trước rồi mới tìm icon; người dùng quen kéo chính cái tab (như video tham chiếu) |
| 02 | Một nhãn "Move here" cho mọi hành động, và vùng tô không khớp kết quả khi gộp | Tách, gộp, đổi chỗ, lật trông giống hệt nhau; khi gộp, vùng tô là island đích nhưng kết quả là cả Bottom View đổi |
| 03 | Mô hình gộp: thả nhóm A lên thanh tab của island B thì B bị kéo về hàng tab (kéo theo mọi nhóm ở đó), chứ A không vào chỗ B | Trái với kỳ vọng "thả vào đâu thì nằm ở đó"; với 3 nhóm trở lên, kết quả khác hẳn điều người dùng nhắm |
| 04 | Đổi thứ tự trên hàng tab nhảy từng bước, không có chuyển động; khung đang kéo không theo con trỏ | Khó theo dõi cái gì đang đi đâu |
| 05 | Con trỏ không đổi khi kéo (I-beam trên lưới), và không có con trỏ "grab" khi rê lên tay nắm | Không có tín hiệu "đang cầm một thứ" |
| 06 | Vùng chết giữa thân không có phản hồi gì | Người dùng không biết là kéo chưa tới vùng thả hay là kéo bị lỗi |

## Ngoài phạm vi

- Độ mượt trên WARP (task 1.2 của change `bottom-view-drop-preview`) vẫn cần chạy riêng trên Cloud PC.
- Kéo nhóm ra cửa sổ riêng.

## Ràng buộc

- nsh 0.10.0 ngắt cú kéo khi node nguồn bị gỡ ra, nên trong lúc kéo không được dựng lại phần chứa nguồn (xem `openspec/changes/bottom-view-drop-preview/design.md`).
- nsh có `Cursor::Grab` / `Cursor::Grabbing` / `Cursor::Move` và `animate_layout`.
