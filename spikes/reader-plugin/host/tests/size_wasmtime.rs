//! Size probe: the same small program with wasmtime's engine and component loading.
#[test]
fn with_wasmtime() {
    let re = regex::Regex::new(r"^\d+$").unwrap();
    let v: serde_json::Value = serde_json::from_str(r#"{"a":1}"#).unwrap();
    assert!(re.is_match("12") && v["a"] == 1);
    let mut cfg = wasmtime::Config::new();
    cfg.wasm_component_model(true).epoch_interruption(true);
    let engine = wasmtime::Engine::new(&cfg).unwrap();
    // An empty component, compiled: pulls in Cranelift and the component runtime.
    let c = wasmtime::component::Component::new(&engine, "(component)").unwrap();
    let _linker: wasmtime::component::Linker<()> = wasmtime::component::Linker::new(&engine);
    drop(c);
}
