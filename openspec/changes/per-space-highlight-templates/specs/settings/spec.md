## MODIFIED Requirements

### Requirement: Trang Log Formats
Trang Log Formats SHALL liệt kê mọi Log Format, mỗi mục có tên, template, glob tên file mà nó tự áp, và nơi đang dùng (Log Space hay số file đang mở), kèm nhãn "built-in" cho Log Format có sẵn. Mỗi mục SHALL có nút Edit… mở trình sửa Log Format, và trang SHALL có nút "+ New Log Format". Log Format built-in SHALL NOT bị xoá.

Trang SHALL có thêm một mục Auto-detect không sửa được, chỉ để giữ Highlight Template. Mỗi mục, kể cả Auto-detect, SHALL có phần Highlight Templates liệt kê các Template của nó với tên, ★ nếu là mặc định, số rule và các rule (ô màu và điều kiện) khi mở ra, cùng số Log Space đang theo. Mỗi Template SHALL đổi tên được (tên trùng trong cùng format SHALL bị từ chối kèm lý do), đặt hoặc bỏ ★, và xoá được theo spec `highlight-template`. Trang SHALL NOT cho thêm, sửa, xoá, đổi màu hay đổi thứ tự rule của Template; phần đó SHALL ghi rằng rule được đổi từ một Log Space. Format chưa có Template SHALL ghi cách tạo: "Lưu thành mẫu mới" trong mục Highlights của một Log Space.

#### Scenario: Log Format đang dùng
- **WHEN** Log Space "api-prod" dùng Log Format "Spring Boot"
- **THEN** mục "Spring Boot" ghi đang dùng bởi api-prod

#### Scenario: Template của một format
- **WHEN** logcat có Template ★ "Default" (2 rule, 3 Log Space theo) và "Crash" (4 rule, 1 Log Space theo)
- **THEN** mục logcat liệt kê "Default ★ · 2 rule · 3 Log Space" và "Crash · 4 rule · 1 Log Space"

#### Scenario: Đổi tên trùng
- **WHEN** người dùng đổi tên "Crash" thành "Default" trong cùng logcat
- **THEN** tên không đổi và trang ghi đã có Template tên đó

#### Scenario: Không sửa rule ở Settings
- **WHEN** người dùng mở Template "Crash" trong trang Log Formats
- **THEN** các rule hiện để xem, không có ô sửa, nút xoá hay kéo thả
