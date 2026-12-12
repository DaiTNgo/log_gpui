## 1. Tô dòng hiện tại

- [ ] 1.1 Trong `inspector.rs`, tô nền hàng của dòng hiện tại khi khối có từ hai dòng; số dòng của hàng đó đậm hơn
- [ ] 1.2 Khi dòng hiện tại đổi trong cùng khối, cuộn vừa đủ để hàng được tô nằm trong tầm nhìn

## 2. Module pretty

- [ ] 2.1 Viết hàm tìm đoạn JSON object / array hợp lệ, khác rỗng, đầu tiên trong một dòng (thử tối đa 8 vị trí mở; bỏ qua dòng trên 256 KB)
- [ ] 2.2 Viết hàm dựng các hàng hiển thị chỉ bằng cách chèn xuống dòng và thụt lề 2 dấu cách, giữ nguyên mọi byte gốc
- [ ] 2.3 Trả về bảng ánh xạ vị trí hiển thị ↔ byte gốc
- [ ] 2.4 Unit test: khứ hồi (bỏ phần chèn ra đúng dòng gốc), thứ tự khoá, số, escape, object rỗng, `{user}` không phải JSON, JSON giữa dòng có text trước và sau

## 3. Inspector

- [ ] 3.1 Công tắc "Pretty" ở header, trước icon chỗ đặt; lưu trạng thái cho cả app, mặc định tắt
- [ ] 3.2 Vẽ dòng đã trình bày khi Pretty bật; hàng thêm ra không có số dòng; Syntax Color cho khoá, chuỗi, số
- [ ] 3.3 Chép: chọn hết ra text lưu trữ; vùng chọn trong phần đã trình bày ra đoạn byte gốc tương ứng
- [ ] 3.4 Tô Marker, Text Highlight, Match qua bảng ánh xạ; tạo Marker từ vùng chọn trong phần đã trình bày
- [ ] 3.5 Thêm lệnh "Inspector: Toggle Pretty" vào Keymap và Command Palette, không gán Shortcut

## 4. Test

- [ ] 4.1 Test bấm một Continuation Line: hiện cả khối, tô đúng hàng; khối một dòng không tô
- [ ] 4.2 Test bật Pretty đổi cách hiển thị; dòng không có JSON không đổi
- [ ] 4.3 Test chép cả Inspector giống nhau khi Pretty bật và tắt; chép một phần ra đoạn của dòng gốc
- [ ] 4.4 Test Marker trong JSON được tô đúng khi Pretty bật
- [ ] 4.5 Test trạng thái Pretty giữ qua lần mở lại
- [ ] 4.6 Chạy test `inspector` của `log_nsh` và unit test của module pretty, không chạy cả bộ

## 5. Tài liệu

- [ ] 5.1 Sửa `CONTEXT.md`: Inspector (tô dòng hiện tại, Pretty chỉ là hiển thị)
- [ ] 5.2 Chạy `openspec validate inspector-block-and-pretty`
