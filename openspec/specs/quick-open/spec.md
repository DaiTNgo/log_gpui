# quick-open Specification

## Purpose
Mở lại bằng một click những gì đã mở hoặc theo dõi gần đây: Recent Opens trong file picker (⌘O). Bấm một Device chỉ kết nối tới nó và hiện Device Files, không tự theo dõi gì (xem device-connection, luật L28).

## Requirements

### Requirement: Recent Opens mở lại bằng một click
File picker SHALL liệt kê Recent Opens: những lần mở hoặc theo dõi gần đây qua picker, kể cả file trên máy và trên server, mỗi mục nhớ file, glob, Device và Log Space đã dùng. Click một mục SHALL làm lại đúng việc đó (Open cho file trên máy, Follow cho file trên server) rồi đóng picker; nhãn Follow hoặc Open kèm ⏎ SHALL hiện khi rê chuột hoặc khi mục đang được chọn. Mỗi mục SHALL có nút ⋯ để mở picker với lựa chọn đó điền sẵn, cho người dùng đổi trước khi mở. Nếu Log Space cũ không còn, hệ thống SHALL tạo Log Space mới như lần đầu. Nếu Log Space cũ đang mở và đã chứa đúng các file đó, hệ thống SHALL chỉ chuyển tới nó.

#### Scenario: Mở lại glob
- **WHEN** Recent Opens có `*.log` trên `prod-2:/var/log/api` đã theo dõi trong "api-prod", và người dùng click mục đó
- **THEN** "api-prod" theo dõi lại `*.log` trên prod-2 và picker đóng

#### Scenario: Đổi trước khi mở
- **WHEN** người dùng bấm ⋯ ở mục `app.log · prod-2:/var/log/api`
- **THEN** picker hiện thư mục `prod-2:/var/log/api/` với `app.log` đã tick và chưa có gì được theo dõi

#### Scenario: Log Space cũ đã bị xoá
- **WHEN** mục `logs.zip` từng mở vào "payments" nhưng "payments" đã bị xoá, và người dùng click mục đó
- **THEN** một Static Log Space mới được tạo cho `logs.zip`
