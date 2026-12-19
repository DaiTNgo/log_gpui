//! Size probe: the same small program without wasmtime (compare the test binaries).
#[test]
fn base() {
    let re = regex::Regex::new(r"^\d+$").unwrap();
    let v: serde_json::Value = serde_json::from_str(r#"{"a":1}"#).unwrap();
    assert!(re.is_match("12") && v["a"] == 1);
}
