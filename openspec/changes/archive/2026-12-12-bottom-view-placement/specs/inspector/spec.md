## MODIFIED Requirements

### Requirement: Chỗ đặt Inspector
Inspector SHALL ở đúng một trong các chỗ, như mọi phần của Bottom View: tab trong Bottom View, Left hoặc Right trong Bottom View, hoặc mở trong cửa sổ riêng. Inspector SHALL NOT nổi trên cửa sổ. Chỗ đặt SHALL chọn được từ menu chuột phải trên tab, từ icon chỗ đặt ở header (có dấu ở chỗ đang dùng), hoặc bằng cách kéo tay nắm ⋮⋮: thả lên vùng tab, vùng Left hay vùng Right của Bottom View SHALL đặt ở đó, thả ra ngoài SHALL để Inspector ở chỗ cũ. Chỗ đã chọn SHALL được nhớ cho toàn ứng dụng.
- Left hoặc Right: Inspector cao bằng Bottom View và tab đang chọn nằm ở bên còn lại; Inspector SHALL không còn trong hàng tab.
- Cửa sổ riêng: Inspector mở trong một cửa sổ của hệ điều hành và vẫn theo dòng đang xem; hàng tab của Bottom View SHALL có một chip "Inspector · own window", bấm vào SHALL đưa Inspector về thành tab.

#### Scenario: Split cạnh Bookmarks
- **WHEN** Bottom View đang ở Bookmarks và người dùng chuột phải tab Inspector rồi chọn "Right"
- **THEN** Bookmarks ở bên trái, Inspector ở bên phải trong Bottom View, và tab Inspector biến khỏi hàng tab

#### Scenario: Inspector bên trái
- **WHEN** Bottom View đang ở Focus Tab và người dùng chọn "Left" cho Inspector
- **THEN** Inspector ở bên trái, Focus Tab ở bên phải

#### Scenario: Thả ra ngoài
- **WHEN** người dùng kéo Inspector rồi thả giữa Main View, ngoài mọi vùng sáng
- **THEN** Inspector ở lại chỗ cũ

#### Scenario: Đưa về từ cửa sổ riêng
- **WHEN** Inspector đang ở cửa sổ riêng và người dùng bấm chip "Inspector · own window"
- **THEN** cửa sổ đó đóng và Inspector là tab đang mở của Bottom View
