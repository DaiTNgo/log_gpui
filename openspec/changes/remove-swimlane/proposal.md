## Why

Swimlane (change `add-swimlane`) không trả lời được những câu hỏi mà nó được làm ra để trả lời: "service nào lỗi trước, service nào im khi service khác bùng lên". Trường hợp dùng chính là một file chứa nhiều service (MODULE là service, có thể tới khoảng 100). Ở trường hợp đó:
- **Mặc định không có làn.** File chỉ có một Log Name nên Lane By là "Không chia", và dải chỉ còn cái menu.
- **Chọn MODULE thì vô ích.** 8 làn là 8 service log nhiều nhất, thường là service khoẻ. Khoảng 92 service còn lại dồn vào "Other", làn này lúc nào cũng có dòng và có lỗi.
- **Không thể hiện độ lớn.** Mỗi ô chỉ có hai thông tin: có dòng hay không, và level cao nhất. Log bận thì làn nào cũng là một vạch liền, nên không thấy cú bùng hay quãng im lặng nào.
- **Không thấy service chết câm.** Service không log gì thì không có lỗi, nên trông y như service khoẻ ít việc.
- **Không theo Filter.** Lọc theo một từ khoá thì làn vẫn y như cũ.

Dải này chiếm chỗ dưới histogram, thêm một nút trên toolbar, thêm việc vào lượt đếm nóng (cả khi Live), và còn lưu trạng thái. Bỏ nó đi bây giờ thì code gọn hơn, trước khi có người dựa vào nó.

## What Changes

- **BREAKING** Bỏ dải Swimlane dưới Time Histogram: các làn, menu "Lane by", gợi ý cột, làn "Other · n" và "(trống)", việc bấm tên làn để Filter, bấm vạch để nhảy tới dòng, và hover.
- **BREAKING** Bỏ nút "Lanes" trên toolbar và Command `view.toggle_lanes` ("View: Show Swimlanes").
- Bỏ Lane By, tức trạng thái theo view (`lane_by`, `file_lane_by`), và setting `show_lanes`. Session và `keymap.json` cũ còn chứa các giá trị này vẫn mở được; các giá trị đó bị bỏ qua.
- Time Histogram không còn chừa lề trái cho tên làn nữa, mà lại trải hết chiều ngang.
- Lượt đếm của histogram (`count_buckets`, cộng dồn khi Live) không còn đếm theo làn.
- **Giữ nguyên**: Log Name Column (cột, công tắc, Filter, ghim), quy tắc tên dùng chung `rotation_name`, và `MAX_DISTINCT` = 1000. Ba thứ này có ích riêng, không phụ thuộc Swimlane.

**Ngoài phạm vi**
- Cách khác để trả lời "ai là nghi phạm" khi có nhiều service, ví dụ một bảng theo service (số dòng, số Error, lỗi đầu tiên, lần cuối thấy, quãng im lâu bất thường so với nhịp của chính service đó). Việc này để một change riêng, làm sau khi thử với log thật.

## Capabilities

### New Capabilities
<!-- không có -->

### Modified Capabilities
- `swimlane`: bỏ toàn bộ capability. Mọi requirement bị gỡ.

## Impact

- Code bỏ:
  - `src/app/swimlane.rs` (toàn bộ),
  - phần làn trong `src/time_histogram.rs` (`Lane`, `LaneBy`, `LaneSet`, `Lanes`, `LaneIds`, đếm và cộng dồn theo làn),
  - phần làn trong `src/app/time_histogram.rs` (`lanes_for`, `lanes_bounds`, `lanes_collapsed`, `lane_hover`, `lanes_shown`, lane trong `Pressed`),
  - phần vẽ dải Swimlane và menu trong `src/ui/time_histogram.rs`,
  - nút Lanes trong `src/app/view/toolbar.rs`, `render_swimlanes` trong `src/app/view/mod.rs`, `set_show_lanes` trong `src/app/view_settings.rs`, `Command::ToggleLanes` trong `src/keymap.rs` và `src/app/commands.rs`,
  - `lane_by` và `file_lane_by` trong `src/workspace/log_space.rs`, `show_lanes` trong `src/workspace/state.rs` và `src/workspace/session.rs`.
- Không đụng tới: `src/index/view_rows.rs`, `src/timeline.rs`, `src/app/live.rs`, `src/space_view.rs`. Chữ "lane" ở đó là các file khi trộn theo thời gian, không liên quan đến Swimlane.
- Test: bỏ `tests/swimlane_test.rs`. Sửa test session có nhắc `show_lanes`. Thêm test rằng session cũ có `show_lanes`, `lane_by` hay `file_lane_by` vẫn đọc được.
- Docs: bỏ mục Swimlane và Lane By trong `CONTEXT.md`. Bỏ `openspec/specs/swimlane/` khi archive.
- Dữ liệu lưu: không cần migration. Trường cũ bị bỏ qua khi đọc, và mất đi ở lần lưu kế tiếp.
