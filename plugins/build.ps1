# Builds Reader Plugins into folders the app installs (Settings > Plugins > Install
# Plugin...): plugins\dist\<name>\ with plugin.toml and the component, and
# plugins\dist\<name>.zip. Same as build.sh, for Windows.
#
#   plugins\build.ps1                      # the samples and the template
#   plugins\build.ps1 path\to\my-plugin    # any plugin folder (Cargo.toml + plugin.toml)
#
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-tools --locked
$ErrorActionPreference = "Stop"

$here = $PSScriptRoot
$dist = Join-Path $here "dist"
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $here "target" }

$dirs = $args
if ($dirs.Count -eq 0) {
    $dirs = @("json-trace", "logcat-otel", "template") | ForEach-Object { Join-Path $here $_ }
}

if (-not (Get-Command wasm-tools -ErrorAction SilentlyContinue)) {
    throw "wasm-tools not found: cargo install wasm-tools --locked"
}

function TomlValue($file, $key) {
    $m = Select-String -Path $file -Pattern "^$key\s*=\s*`"([^`"]*)`"" | Select-Object -First 1
    if ($m) { $m.Matches[0].Groups[1].Value } else { "" }
}

foreach ($d in $dirs) {
    $dir = (Resolve-Path $d).Path
    $crate = TomlValue (Join-Path $dir "Cargo.toml") "name"
    $name = TomlValue (Join-Path $dir "plugin.toml") "name"
    $wasm = TomlValue (Join-Path $dir "plugin.toml") "wasm"
    if (-not $crate -or -not $name -or -not $wasm) { throw "${dir}: no crate name, plugin name or wasm" }
    Write-Host "== $name ($crate)"

    cargo build --release --target wasm32-unknown-unknown --manifest-path (Join-Path $dir "Cargo.toml")
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    $core = Join-Path $env:CARGO_TARGET_DIR ("wasm32-unknown-unknown\release\" + $crate.Replace("-", "_") + ".wasm")

    $out = Join-Path $dist $name
    $zip = Join-Path $dist "$name.zip"
    if (Test-Path $out) { Remove-Item -Recurse -Force $out }
    if (Test-Path $zip) { Remove-Item -Force $zip }
    New-Item -ItemType Directory -Force $out | Out-Null
    wasm-tools component new $core -o (Join-Path $out $wasm)
    if ($LASTEXITCODE -ne 0) { throw "wasm-tools component new failed" }
    $imports = wasm-tools component wit (Join-Path $out $wasm) | Select-String "^\s*import " | Where-Object { $_.Line -notmatch "import logapp:telemetry/types@" }
    if ($imports) { throw "$name imports something (WASI?): the app will not load it`n$imports" }
    Copy-Item (Join-Path $dir "plugin.toml") $out
    Compress-Archive -Path $out -DestinationPath $zip
    Write-Host "   $out"
}
