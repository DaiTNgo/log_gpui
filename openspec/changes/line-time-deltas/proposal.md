## Why

Câu hỏi người đọc log hỏi nhiều nhất là "mất bao lâu": từ dòng này tới dòng kia, từ dòng trước cùng module, từ lúc bắt đầu. Hiện app không tính giúp phép nào; người dùng phải đọc hai timestamp rồi trừ nhẩm, dễ sai khi qua phút hay qua giờ.

## What Changes

- **Δt của vùng chọn ở status bar**: khi Line Selection có từ hai dòng, status bar ghi số dòng và khoảng thời gian giữa dòng sớm nhất và dòng muộn nhất, ví dụ "3 lines · Δt 2.384 s".
- **Dải Time trong Inspector**, nằm trên phần text của dòng hiện tại, mỗi phép so một dòng:
  - "Since previous line": so với dòng có timestamp ngay phía trên trong view.
  - "Since previous `<MODULE>` line": so với dòng gần nhất phía trên có cùng giá trị MODULE.
  - "Since previous line of this file": chỉ trong Log Space có từ hai file.
  - "Since first line" (Static Log Space) hoặc "Since last Break" (Live Log Space).
- **Mỗi dòng trong dải Time bấm được**: nhảy tới dòng đang được so.
- Phép so không có gì để so thì không hiện. Tìm dòng cùng MODULE và cùng file chạy nền, có giới hạn; quá giới hạn ghi "none nearby".
- Continuation Line dùng timestamp của Parent Line.
- Định dạng khoảng thời gian dùng chung một hàm với dấu khoảng lặng của change `main-view-navigation`.

**Ngoài phạm vi:**
- Cho người dùng chọn cột tùy ý để so ("cùng thread", "cùng request id"): để sau, tránh thành bảng cấu hình.
- Cột thời gian tương đối trong Main View, hay "dòng mốc" do người dùng đặt.
- Δt trong menu chuột phải.

## Capabilities

### New Capabilities

- `time-delta`: Δt của Line Selection ở status bar và dải Time của Inspector cho dòng hiện tại.

### Modified Capabilities

(không có: requirement "Inspector luôn hiện đủ text" vẫn đúng, dải Time là phần thêm phía trên text)

## Impact

- `crates/log_nsh/src/status_bar.rs`: chỗ ghi Δt khi có Line Selection từ hai dòng.
- `crates/log_nsh/src/inspector.rs`: dải Time phía trên `body`.
- `crates/log_nsh/src/marks.rs`: đọc Line Selection (`marks.lines`).
- `crates/log_nsh/src/live/`: Break gần nhất phía trên một dòng (`Info.breaks`).
- Hàm định dạng khoảng thời gian: dùng chung với `time-gap-mark` (đặt ở `log_core` hoặc một module chung của `log_nsh`).
- `crates/log_nsh/tests/`: test mới.
- `CONTEXT.md`: định nghĩa Inspector thêm dải Time.

Phụ thuộc: nếu `main-view-navigation` chưa làm, change này tự thêm hàm định dạng và change kia dùng lại.
