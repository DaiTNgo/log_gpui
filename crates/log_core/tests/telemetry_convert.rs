//! The converters a Telemetry Mapping picks from (spec `telemetry-mapping`).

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
fn time_epoch_units_by_size_and_iso() {
    assert_eq!(parse_time("1765900000", None), Ok(1_765_900_000_000_000_000));
    assert_eq!(parse_time("1765900000000", None), Ok(1_765_900_000_000_000_000));
    assert_eq!(parse_time("1765900000000000", None), Ok(1_765_900_000_000_000_000));
    assert_eq!(parse_time("1765900000000000000", None), Ok(1_765_900_000_000_000_000));
    assert_eq!(parse_time("1765900000.5", None), Ok(1_765_900_000_500_000_000));
    assert_eq!(parse_time("1765900000", Some(TimeUnit::Ms)), Ok(1_765_900_000_000_000));
    assert_eq!(parse_time("2025-12-16T15:46:40.412Z", None), Ok(1_765_900_000_412_000_000));
    assert_eq!(parse_time("2025-12-16T17:46:40.412+02:00", None), Ok(1_765_900_000_412_000_000));
    assert_eq!(parse_time("2025-12-16 15:46:40.412", None), Ok(1_765_900_000_412_000_000));
    assert_eq!(parse_time("2025-12-16 15:46:40,412", None), Ok(1_765_900_000_412_000_000));
    assert_eq!(parse_time("yesterday", None), Err(Reason::NotTime));
}

#[test]
fn duration_with_units() {
    assert_eq!(parse_duration("412ms", None), Ok(412_000_000));
    assert_eq!(parse_duration("1.2s", None), Ok(1_200_000_000));
    assert_eq!(parse_duration("350us", None), Ok(350_000));
    assert_eq!(parse_duration("350µs", None), Ok(350_000));
    assert_eq!(parse_duration("2m", None), Ok(120_000_000_000));
    assert_eq!(parse_duration("412", Some(TimeUnit::Ms)), Ok(412_000_000));
    assert_eq!(parse_duration("412", None), Err(Reason::NoUnit));
    assert_eq!(parse_duration("fast", None), Err(Reason::NotDuration));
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
    assert_eq!(parse_severity("WARN", &[]), Ok(Severity::WARN));
    assert_eq!(parse_severity("E", &[]), Ok(Severity::ERROR));
    assert_eq!(parse_severity("17", &[]), Ok(Severity(17)));
    assert!(parse_severity("99", &[]).is_err());
}

#[test]
fn kv_pairs_with_quotes() {
    let a = parse_kv(r#"http.method=POST http.route="/orders" note="say \"hi\"", n=3"#).unwrap();
    assert_eq!(attr(&a, "http.method"), Some(&AttrValue::Str("POST".into())));
    assert_eq!(attr(&a, "http.route"), Some(&AttrValue::Str("/orders".into())));
    assert_eq!(attr(&a, "note"), Some(&AttrValue::Str("say \"hi\"".into())));
    assert_eq!(attr(&a, "n"), Some(&AttrValue::Str("3".into())));
    assert_eq!(parse_kv("").unwrap(), vec![]);
    assert_eq!(parse_kv("just words"), Err(Reason::NotKv));
    assert_eq!(parse_kv(r#"a="unclosed"#), Err(Reason::NotKv));
}

#[test]
fn json_nested_keys_joined_with_dots() {
    let a = parse_json_attrs(r#"{"http":{"method":"GET","status":200},"ok":true,"tags":["a","b"]}"#).unwrap();
    assert_eq!(attr(&a, "http.method"), Some(&AttrValue::Str("GET".into())));
    assert_eq!(attr(&a, "http.status"), Some(&AttrValue::Int(200)));
    assert_eq!(attr(&a, "ok"), Some(&AttrValue::Bool(true)));
    assert_eq!(attr(&a, "tags"), Some(&AttrValue::Array(vec![AttrValue::Str("a".into()), AttrValue::Str("b".into())])));
    assert_eq!(parse_json_attrs("[1,2]"), Err(Reason::NotJson));
    assert_eq!(parse_number("4.5"), Ok(AttrValue::Double(4.5)));
    assert_eq!(parse_number("x"), Err(Reason::NotNumber));
}
