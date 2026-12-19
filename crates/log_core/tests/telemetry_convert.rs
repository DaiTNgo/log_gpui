//! What the built-in OTLP reader reads ids, kinds and statuses with (spec `telemetry-mapping`).

use log_core::telemetry::convert::*;
use log_core::telemetry::model::*;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn id_hex_uuid_base64_and_none() {
    let h = parse_id("5b8efff798038103d269b633813fc60c", 16).unwrap().unwrap();
    assert_eq!((hex(&h.bytes).as_str(), h.base64), ("5b8efff798038103d269b633813fc60c", false));
    let u = parse_id("5b8efff7-9803-8103-d269-b633813fc60c", 16).unwrap().unwrap();
    assert_eq!(hex(&u.bytes), "5b8efff798038103d269b633813fc60c");
    let b = parse_id("W47/95gDgQPSabYzgT/GDA==", 16).unwrap().unwrap();
    assert_eq!((hex(&b.bytes).as_str(), b.base64), ("5b8efff798038103d269b633813fc60c", true));
    // A 64-bit trace id is padded on the left.
    assert_eq!(hex(&parse_id("d269b633813fc60c", 16).unwrap().unwrap().bytes), "0000000000000000d269b633813fc60c");
    assert_eq!(parse_id("", 8), Ok(None));
    assert_eq!(parse_id("0000000000000000", 8), Ok(None));
    assert_eq!(parse_id("n/a", 16), Err(Reason::NotId));
}

#[test]
fn enums_default_tables_and_overrides() {
    assert_eq!(parse_kind("SERVER", &[]), Ok(SpanKind::Server));
    assert_eq!(parse_kind("SPAN_KIND_CLIENT", &[]), Ok(SpanKind::Client));
    assert_eq!(parse_kind("2", &[]), Ok(SpanKind::Server));
    assert_eq!(parse_status("fail", &[]), Ok(StatusCode::Error));
    assert_eq!(parse_status("STATUS_CODE_OK", &[]), Ok(StatusCode::Ok));
    assert_eq!(parse_status("WEIRD", &[]), Err(Reason::UnknownValue("WEIRD".into())));
    let ov = vec![("WEIRD".to_string(), "error".to_string())];
    assert_eq!(parse_status("weird", &ov), Ok(StatusCode::Error));
}
