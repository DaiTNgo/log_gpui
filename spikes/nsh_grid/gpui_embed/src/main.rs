//! Task 1.10 probe: not compiled, not run: only resolved (see Cargo.toml).
//! Shows what the embedding would look like. NOT VERIFIED beyond dependency
//! resolution.
fn main() {
    // use nsh_platform_gpui::{App, AppOptions, AppView, Bundle, set_ui_sets};
    // set_ui_sets(vec![nsh_base::registry()]);
    // ... open a gpui-kit window, then in its root view:
    // let options = AppOptions { inline_root: true, ..AppOptions::default() };
    // let view = cx.new(|cx| AppView::new(options, window, cx));
    // view.read(cx).load(App::Js(Bundle::source(std::fs::read_to_string(".nsh/out/bundle.js").unwrap())));
}
