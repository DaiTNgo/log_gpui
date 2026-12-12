## ADDED Requirements

### Requirement: Mục Columns không hiện số đếm
Mục Columns SHALL NOT hiện số cột đang bật, và SHALL NOT hiện số dòng cạnh một Detected Field: mỗi dòng của mục chỉ có tên cột và công tắc, hoặc ghi chú thay cho công tắc. Các Detected Field SHALL được sắp theo số dòng có field đó, nhiều nhất ở trên. Nhãn "+N hidden" ở Column Header SHALL giữ con số của nó.

#### Scenario: Dòng đầu
- **WHEN** người dùng mở mục Columns với ba cột đang bật
- **THEN** dòng đầu của mục không ghi "3 shown" hay con số nào

#### Scenario: Detected Field
- **WHEN** mục Columns liệt kê Detected Field `user` có ở 1 204 dòng
- **THEN** dòng của `user` chỉ có tên và công tắc

#### Scenario: Nhãn hidden giữ số
- **WHEN** hai cột đang bị tắt
- **THEN** Column Header vẫn ghi "+2 hidden"
