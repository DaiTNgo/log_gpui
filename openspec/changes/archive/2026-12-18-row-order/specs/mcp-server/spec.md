## ADDED Requirements

### Requirement: get_state cho biết Row Order
`get_state` SHALL ghi Row Order của mỗi Log Space đang mở (`received`, `time`, `file` hoặc `auto`), để agent biết các hàng `read_rows` trả về có theo thứ tự thời gian hay không.

#### Scenario: Live Log Space ở Received
- **WHEN** agent gọi `get_state` lúc Live Log Space "api-prod" đang ở Received
- **THEN** mục của "api-prod" có `row_order: "received"`
