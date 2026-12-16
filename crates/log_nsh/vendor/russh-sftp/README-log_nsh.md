Vendored copy of russh-sftp 4.0.0 (crates.io), changed only in its wasm32
`wasm-bindgen-futures` requirement: `^0.4.80` -> `^0.4.79`.

Why: wasm-bindgen-futures 0.4.80 pins wasm-bindgen =0.2.130 (and js-sys 0.3.107
too), while nsh-gpu 0.10.0 pins wasm-bindgen =0.2.129 (wasm32 only). Cargo
resolves all targets together, so the two cannot both hold. 0.4.79 pins
=0.2.129. Only the wasm32 target is affected; native builds never see it.
Remove this patch once nsh-gpu or russh-sftp moves on.
