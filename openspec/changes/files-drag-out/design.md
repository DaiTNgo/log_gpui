## Context

Tách từ `files-panel-sftp-parity` (Decision 11, nhóm task 8). nsh-core 0.10.0 chỉ nhận file kéo vào app. `drag_value` chỉ dùng được giữa các phần trong app. App phải chạy được trên macOS và trên Windows 11 Cloud PC không có GPU.

## Goals / Non-Goals

**Goals:**
- Kéo file và thư mục từ Device Files ra Finder, Explorer hay desktop để tải về đúng chỗ thả.
- Tải qua hàng đợi Transfer sẵn có, có tiến độ và Cancel.

**Non-Goals:**
- Kéo giữa hai Device với nhau.
- Kéo ra các app khác ngoài trình quản lý file (ví dụ thả vào một email).

## Decisions

### 1. Nguồn kéo trong nsh-core

Thêm vào nsh-core một API kiểu `drag_files_out(names, provider)`. Trên macOS dùng `NSFilePromiseProvider`: Finder cho biết thư mục đích, app tải về đó. Trên Windows dùng `IDataObject` với `CFSTR_FILEDESCRIPTOR`/`CFSTR_FILECONTENTS`, hoặc CF_HDROP trỏ vào thư mục tạm rồi chép.

### 2. Cách dự phòng

Nếu nsh chưa làm được sớm: tải vào một thư mục tạm, rồi kéo ra như file local (CF_HDROP hoặc NSURL). Nhược điểm: phải tải xong mới kéo được, nên chỉ hợp với file nhỏ.

### 3. Tải qua Transfers

Khi biết thư mục đích, mỗi dòng kéo ra được xếp như "Download to…" vào thư mục đó, kể cả hỏi khi trùng tên (Keep both là nút chính).

## Risks / Trade-offs

- [Phụ thuộc nsh] → Làm spike trước (task 1.1); nếu không được thì dùng cách dự phòng.
- [Windows Cloud PC] → Kéo thả qua phiên remote có thể khác máy thật; phải thử bằng tay ở đó.

## Open Questions

- nsh là repo người dùng tự sửa được, hay phải chờ upstream có API kéo ra ngoài?
