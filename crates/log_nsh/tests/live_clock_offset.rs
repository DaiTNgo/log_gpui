//! A Clock Offset on the files of a Log Space (multi-device-live-space 2.1,
//! 2.3): the rows are ordered by the time in the file plus its Device's
//! offset, and Go to Time and the time of a row (Time Delta) read that
//! adjusted time. With the offset back at 0 ("Giờ như trong file") the
//! order is the one of the times as written. Not headless: a `Space` made
//! from lines in memory, as a Live Log Space builds it in Row Order Time
//! (`Space::of_read` is the build by time; the Clock Offset applies only
//! there, and a Live Log Space in Received or File gives its files none,
//! `LiveSpace::offset_for_row`).

use log_core::space_view::ParsedFile;
use log_nsh::file::clock_ms;
use log_nsh::space::{Reading, Space, SpaceFile};

const API: &str = "2026-12-08 10:42:07.112 INFO api POST /api/checkout\n\
2026-12-08 10:42:08.500 INFO api checkout done\n";

/// prod-2's clock is 1.2 s slow: "authorize start" reads before the request it answers.
const PAYMENT: &str = "2026-12-08 10:42:05.980 INFO payment authorize start\n\
2026-12-08 10:42:08.000 INFO payment authorized\n";

/// The space of `api` (file 0) and `payment` (file 1, prod-2) with `payment` moved by `offset_ms`.
fn space(offset_ms: i64) -> Space {
    let api = SpaceFile::read("api".into(), "prod-1:/var/log/api/app.log".into(), ParsedFile::from_text(API));
    let payment = SpaceFile::read("payment".into(), "prod-2:/srv/payment/app.log".into(), ParsedFile::from_text(PAYMENT)).with_clock_offset_ms(offset_ms);
    Space::of_read("checkout-prod".into(), vec![api, payment], Reading::default(), 4, 2)
}

fn places(s: &Space) -> Vec<(usize, usize)> {
    (0..s.len()).map(|n| s.at(n).unwrap()).collect()
}

fn messages(s: &Space) -> Vec<String> {
    s.parsed(0, s.len()).iter().map(|r| r.message().to_string()).collect()
}

#[test]
fn an_offset_orders_the_rows_by_the_adjusted_time_and_zero_gives_the_order_as_written() {
    let plain = space(0);
    assert_eq!(messages(&plain), ["payment authorize start", "api POST /api/checkout", "payment authorized", "api checkout done"]);
    assert_eq!(places(&plain), [(1, 0), (0, 0), (1, 1), (0, 1)]);

    let fixed = space(1200);
    assert_eq!(messages(&fixed), ["api POST /api/checkout", "payment authorize start", "api checkout done", "payment authorized"]);
    assert_eq!(places(&fixed), [(0, 0), (1, 0), (0, 1), (1, 1)]);
    assert_eq!((fixed.offset_us(0), fixed.offset_us(1)), (0, 1_200_000));

    // Offset back to 0 (or "Giờ như trong file" on): the first order, rebuilt.
    assert_eq!(places(&space(0)), places(&plain));
    // A negative offset moves the line the other way.
    assert_eq!(places(&space(-3000)), [(1, 0), (1, 1), (0, 0), (0, 1)]);
}

#[test]
fn the_time_of_a_row_is_the_adjusted_one_and_the_lines_own_time_is_not_changed() {
    let fixed = space(1200);
    // Row 0 is the request (07.112), row 1 "authorize start" (05.980 + 1.2 s = 07.180).
    let (request, authorize) = (fixed.own_time(0).unwrap(), fixed.own_time(1).unwrap());
    assert_eq!(authorize - request, 68_000);
    assert_eq!(fixed.row_time(1).unwrap().0, Some(authorize));
    // The time the row shows is the one in the file.
    assert!(fixed.parsed(1, 1)[0].time().contains("10:42:05.980"), "{}", fixed.parsed(1, 1)[0].time());
    // Without the offset the same row is 1.132 s before the request.
    let plain = space(0);
    assert_eq!(plain.own_time(1).unwrap() - plain.own_time(0).unwrap(), 7_112_000 - 5_980_000);
}

#[test]
fn go_to_time_finds_the_first_row_at_or_after_the_adjusted_time() {
    let at = |s: &Space, t: &str| s.first_at_or_after(clock_ms(t).unwrap()).map(|(n, _)| n);
    // Written times: payment 05.980, api 07.112, payment 08.000, api 08.500.
    let plain = space(0);
    assert_eq!(at(&plain, "10:42:07.150"), Some(2));
    // Adjusted: api 07.112, payment 07.180, api 08.500, payment 09.200.
    let fixed = space(1200);
    assert_eq!(at(&fixed, "10:42:07.150"), Some(1));
    assert_eq!(at(&fixed, "10:42:09"), Some(3));
    assert_eq!(at(&fixed, "10:42:09.300"), None);
    // Back at 0: as before.
    assert_eq!(at(&space(0), "10:42:07.150"), Some(2));
}
