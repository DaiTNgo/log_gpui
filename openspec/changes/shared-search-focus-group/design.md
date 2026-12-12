## Context

Trong `log_nsh`, `focus_pane::FTab` giữ `number`, `query`, `regex`, `find`, `find_regex`, `find_filter`, `pen`. `Fp.tabs` là danh sách tab, `Fp.active` là tab đang mở; `Fp.listed` là các dòng qua Filter và Search của tab đang mở, `Fp.shown` là `listed` hoặc chỉ các dòng Find tìm thấy khi Find Filter bật. Ô Search ở view bar sửa `query` của tab đang mở, và chỉ Match của tab đang mở được đánh dấu ở Main View. `bottom.rs` lưu các Focus Tab cùng tab đang mở vào `bottom_tabs.tsv`.

`CONTEXT.md` ghi: Focus Tab là tab đánh số có Search Expression riêng và Focus Find riêng; số không dùng lại khi tab còn mở; Find Filter không được nhớ. Dormant Tab giữ Focus Tabs và Search Expression.

Người dùng đã chốt: Search áp dụng cho cả nhóm Focus Tab; mỗi tab có Find và Find Filter riêng; một tab thì không số, từ hai thì đánh số; cửa sổ riêng mới ghi điều kiện Search làm tiêu đề; không nhớ gì qua lần mở lại; Find Filter giữ.

## Goals / Non-Goals

**Goals:**

- Ô Search có một nghĩa duy nhất trong một Log Space.
- Giải thích được một dòng vì sao có trong một Focus Tab bằng ba điều: Filter, Search, và Find của tab nếu phễu bật.
- Mở lại Log Space luôn bắt đầu từ trạng thái sạch, đoán trước được.

**Non-Goals:**

- Không đổi cú pháp Search hay Focus Find, không đổi Search Highlight (bút tô).
- Không đổi cách Filter được nhớ.
- Không sửa `log_gpui`.

## Decisions

### 1. Search và Regex chuyển từ tab về Log Space

Bỏ `query` và `regex` khỏi `FTab`. Mỗi Log Space có một Search Expression và một công tắc Regex, nằm cạnh Filter của nó trong trạng thái của Log Space (trong phiên). `Fp.listed` phụ thuộc (Log Space, Filter, Search), không phụ thuộc tab; đổi Focus Tab chỉ tính lại `shown` từ Find của tab.

Hệ quả có lợi: Match ở Main View là một tập duy nhất; đổi tab không chạy lại Scan của Search.

Cân nhắc khác: giữ Search riêng mỗi tab và chỉ thêm tuỳ chọn "dùng chung". Loại: hai chế độ là thứ phải giải thích; người dùng muốn một.

### 2. Tab mới bắt đầu trống; Duplicate chép Find

"New Focus Tab" tạo tab với Focus Find rỗng và Find Filter tắt, nên ban đầu nó liệt kê giống tab khác; người dùng gõ Find rồi bật phễu để thu hẹp. "Duplicate tab" chép text Find, Regex của Find và Find Filter.

### 3. Số của tab: ẩn khi một, hiện khi nhiều, về 1 khi còn một

Một Focus Tab: hàng tab ghi tên nhóm không kèm số. Từ hai tab: mỗi tab kèm số. Số không dùng lại khi còn từ hai tab (giữ quy tắc cũ, để "tab 2" không đổi nghĩa giữa chừng). Khi đóng bớt còn một tab, tab đó nhận lại số 1, để lần mở tab kế tiếp cho ra 1 và 2.

### 4. Tiêu đề cửa sổ riêng

`<Search>` khi Find Filter của tab tắt; `<Search> · <Find>` khi bật. Search rỗng thì ghi tên Log Space. Tiêu đề đổi theo khi Search hay Find đổi. Trong hàng tab của Bottom View, chip của tab đang ở cửa sổ riêng vẫn ghi tên nhóm và số như các tab khác.

### 5. Không nhớ qua lần mở lại, giữ trong phiên

Search, Regex của Search và nhóm Focus Tab sống trong trạng thái phiên của Log Space:

| Việc | Kết quả |
|---|---|
| Chuyển sang tab Log Space khác rồi quay lại | Giữ nguyên |
| Tab thành Warm hay Dormant rồi được chọn lại | Giữ nguyên |
| Đóng Log Space rồi mở lại | Bắt đầu lại |
| Thoát app rồi mở lại | Bắt đầu lại |

`bottom_tabs.tsv` thôi ghi Focus Tab; phần Bookmarks lists trong file đó giữ nguyên. Dòng Focus Tab trong file cũ bị bỏ qua khi đọc.

Giữ trong phiên vì so hai Log Space bằng cách bấm qua lại là việc thường xuyên; mất Search mỗi lần bấm thì không dùng được.

### 6. Ghi chú điền sẵn của Bookmark

`<Search>`, rồi ` · <Find>` nếu Find Filter của tab bật, rồi ` · <tóm tắt Filter>`. Phần nào rỗng thì bỏ cùng dấu ngăn của nó.

### 7. Find Filter vẫn không được nhớ

Vì cả nhóm Focus Tab bắt đầu lại mỗi lần mở, câu hỏi "có nhớ Find Filter không" tự hết: không có tab nào sống qua lần mở lại.

## Risks / Trade-offs

- [Người đang dùng nhiều tab để giữ nhiều Search khác nhau mất cách làm đó] → Dùng Find Filter của từng tab thay thế; history (change khác) lấy lại Search cũ nhanh. Đây là đánh đổi người dùng đã chọn.
- [Mở lại app mất Search đang dùng dở] → Có chủ đích; history giữ 20 điều kiện gần nhất.
- [Hai tab mới giống hệt nhau gây thắc mắc] → Tab mới đặt con trỏ vào ô Focus Find để người dùng gõ ngay.
- [Các change chưa archive (`add-focus-pane`, `detach-focus-pane`) còn mô tả Search theo tab] → Ghi chú trong tasks để sửa hoặc bỏ phần đó khi archive.
- [Test đang dựng nhiều tab với Search khác nhau] → Viết lại theo Find Filter.

## Migration Plan

Không chuyển dữ liệu: Focus Tab và Search đã lưu của bản cũ bị bỏ qua khi đọc. Không cần rollback dữ liệu vì file cũ không bị ghi đè phần khác.

## Open Questions

- Trong `log_nsh`, `Fp` và `bottom_tabs.tsv` có vẻ là trạng thái của cả cửa sổ chứ không theo từng Log Space. Cần xác nhận khi làm; nếu đúng, change này đồng thời đưa nhóm Focus Tab về theo Log Space (trong phiên).

  **Kết quả (task 1.1):** `Fp` là tín hiệu của cửa sổ, nhưng nhóm Focus Tab đã theo từng Log Space (và từng File View): `saved::ViewState` của mỗi `SpaceEntry` giữ `query`, `regex`, `focus_tabs`, `focus_active`; `ViewState::capture` ghi chúng khi rời tab Log Space và `ViewState::apply` đặt lại khi tab đó hiện. `bottom_tabs.tsv` là của cửa sổ: nó chỉ đặt nhóm Focus Tab lúc khởi động, rồi Log Space hiện ra ghi đè. Vì vậy task 2.4 không phải chuyển gì; change này chỉ: bỏ Search khỏi `FTab`, không ghi `query`/`regex`/`focus_tabs`/`focus_active` vào `spaces.json` (`#[serde(skip)]`), quên chúng khi tab của view bị đóng (`SpaceEntry::forget_session`), và thôi ghi Focus Tab vào `bottom_tabs.tsv`.
