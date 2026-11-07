## Context

Change `add-swimlane` đã được merge (8da857c) và archive (06466aa). Ngoài Swimlane, change này còn đưa vào ba thứ có ích riêng: Log Name Column, module `rotation_name`, và `MAX_DISTINCT` = 1000. Swimlane nằm rải ở các tầng sau:

```
 tầng lưu      LogSpace.lane_by / file_lane_by,  WorkspaceState.show_lanes, session.show_lanes
 tầng đếm      time_histogram.rs: Lane, LaneBy, LaneSet, Lanes, LaneIds,
               Alongside.lanes, Buckets.lanes, count(.., tally), append(.., lanes)
 tầng app      app/swimlane.rs (toàn bộ), app/time_histogram.rs (CountKey.lanes,
               lanes_for, lanes_bounds, lanes_collapsed, lane_hover, Pressed.lane, lanes_shown)
 tầng vẽ       ui/time_histogram.rs: LaneMenu, LaneRow, LanesProps, paint_lanes,
               NAMES_WIDTH (lề của histogram), tham số `lanes` của axis_area
 lệnh/toolbar  Command::ToggleLanes ("view.toggle_lanes"), nút Lanes, set_show_lanes
```

Trong code còn có những chỗ dùng chữ "lane" với nghĩa khác: `index/view_rows.rs` (`Lane`, `Merger`), `timeline.rs`, `space_view.rs` và `app/live.rs` (`lane_ts`). Ở đó "lane" là mỗi file khi trộn các file theo thời gian, không liên quan đến Swimlane.

## Goals / Non-Goals

**Goals:**
- Gỡ hết Swimlane ở mọi tầng, không để lại code chết hay cờ tắt.
- Lượt đếm của histogram trở lại hình dạng trước Swimlane: không có tham số làn, không có mảng phẳng.
- Session và `keymap.json` cũ vẫn mở được.
- Giữ nguyên Log Name Column, `rotation_name` và `MAX_DISTINCT`.

**Non-Goals:**
- Revert cả merge `add-swimlane`.
- Đổi cách vẽ hoặc hành vi của Time Histogram, ngoài việc trả lại phần lề trái.
- Thêm thứ thay thế (bảng nghi phạm theo service). Việc đó thuộc một change sau.

## Decisions

### D1. Gỡ hẳn, không giấu sau công tắc
Xoá code thay vì để mặc định tắt hoặc giấu sau một feature flag.

*Đã cân nhắc:* đặt `show_lanes` mặc định tắt. Bỏ phương án này vì lượt đếm, trạng thái lưu và UI vẫn phải được duy trì cho một tính năng mà ta đã kết luận là không có ý nghĩa. Nếu sau này có cách nhìn theo service tốt hơn, nó sẽ có thiết kế riêng và không dựa trên `LaneSet`.

### D2. Gỡ bằng tay, không `git revert` merge
Merge 8da857c gộp cả Log Name Column, `rotation_name` (tách từ `remote/rotated.rs`), `MAX_DISTINCT`, golden test của view index và các thay đổi ở filter panel. Revert sẽ kéo theo tất cả những thứ đó, và còn va chạm với các commit sau. Vì vậy gỡ theo từng tầng ở trên.

### D3. Session và keymap cũ: để serde bỏ qua
- Bỏ hẳn các trường `lane_by` và `file_lane_by` (trong `LogSpace`) và `show_lanes` (trong `WorkspaceState` và session). Code hiện không dùng `deny_unknown_fields` ở đâu cả, nên serde sẽ bỏ qua các key này khi đọc file cũ, và lần lưu sau sẽ không ghi lại chúng.
- `Keymap::load` đã bỏ qua id lệnh lạ (`Command::from_id` trả `None`). Vì vậy `"view.toggle_lanes"` trong `keymap.json` cũ bị bỏ qua, và cũng không được ghi lại.
- Thêm test đọc một session JSON cũ có cả ba trường đó, để chặn trường hợp sau này ai đó bật `deny_unknown_fields`.

*Đã cân nhắc:* giữ các trường với `#[serde(skip_serializing)]` để "đọc rồi bỏ". Không cần, vì serde đã bỏ qua key lạ.

### D4. Lượt đếm trở lại một chiều
Bỏ `Alongside.lanes`, `Buckets.lanes`, tham số `tally` của `count` và tham số `lanes` của `append`. Bỏ cả điều kiện "đổi có/không có làn thì tính lại toàn bộ" trong `append`, và trường `lanes` trong `CountKey`. Lượt đếm vẫn đếm `filtered` và `matched` như trước.

### D5. Histogram trải hết chiều ngang; `axis_area` chỉ còn phục vụ histogram
Bỏ `NAMES_WIDTH` cùng phần lề mà histogram chừa ra khi dải Swimlane hiện. `axis_area` được tách ra để histogram và dải làn dùng chung. Giờ nó chỉ còn một nơi gọi, nên bỏ tham số `lanes` (và phần nhận diện bấm vào làn nào trong `Pressed`). Hàm được giữ nguyên, không gộp ngược vào histogram, để diff nhỏ.

### D6. Docs
Bỏ mục **Swimlane** và **Lane By** trong `CONTEXT.md`. Bỏ chú thích đầu file về dải Swimlane trong `src/ui/time_histogram.rs`. `openspec/specs/swimlane/` sẽ được gỡ khi archive change này, theo các delta REMOVED.

## Risks / Trade-offs

- [Gỡ nhầm "lane" của bộ trộn file] → Proposal và tasks liệt kê rõ các file không được đụng. Golden test `tests/golden/view_index/*` sẽ báo nếu thứ tự trộn bị đổi.
- [Session cũ không mở được nếu có struct dùng `deny_unknown_fields`] → Test ở D3.
- [Người dùng đã gán phím cho "View: Show Swimlanes"] → Phím đó không còn làm gì, và không có thông báo. Chấp nhận được, vì tính năng mới có hai ngày.
- [Mất dữ liệu có ích] → Không mất gì: Lane By chỉ là một lựa chọn hiển thị.

## Migration Plan

Không cần migration dữ liệu. Session cũ được đọc và bỏ qua các trường của Swimlane. Muốn rollback thì revert commit của change này.

## Open Questions

- Có nên giữ ghi chú về các câu hỏi gốc ("ai lỗi trước", "ai im bất thường") và ý tưởng bảng nghi phạm ở đâu đó, ví dụ một issue trong `.scratch/`, để change sau tiếp nối không?
