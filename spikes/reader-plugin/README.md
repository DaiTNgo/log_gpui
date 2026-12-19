# Spike: Reader Plugin (change `reader-plugins`, task group 1)

Measures, on a generated logcat file with spans cut into Chunks:
reading every line with a regex (stand-in for the old Telemetry Mapping path),
the plugin logic natively, the WASM plugin fed one block of bytes per batch,
and the WASM plugin fed one string per line; plus Cranelift compile, cache,
instantiate, reading one span again, and the size wasmtime adds.

```bash
cd plugin && cargo build --release --target wasm32-unknown-unknown
cd ../host && cargo test --release --test spike -- --nocapture
cargo test --release --test size_base --test size_wasmtime   # then compare the two test binaries in target/release/deps
```

`SPIKE_LINES=200000` makes a smaller file. Results: `RESULTS.md`.
