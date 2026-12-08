//! Running a Scan from a command: work on a background thread whose
//! results come back one by one to the model thread through the inbox.
//!
//! `Cx::spawn_bg` delivers one result; a Scan reports as it goes (the
//! Matches found so far show while it runs), so it sends many. A result for
//! a Scan that was replaced is dropped by `on_item`, which checks the Scan's
//! generation as the GPUI loop did; the Scan itself stops through its own
//! cancel flag (`FilterScan`, `SearchScan`, `PaintScan` set it on drop).

use crate::ui_model::cx::Cx;
use std::sync::Arc;

/// Run `work` on the runtime's spawner. Every item it hands to `send` is
/// applied with `on_item` on the model thread, in order.
pub fn spawn_stream<M: 'static, T: Send + 'static>(
    cx: &mut Cx<M>,
    work: impl FnOnce(&dyn Fn(T)) + Send + 'static,
    on_item: impl Fn(&mut M, &mut Cx<M>, T) + Send + Sync + 'static,
) {
    let rt = cx.runtime().clone();
    let inbox = rt.inbox.clone();
    let on_item = Arc::new(on_item);
    rt.spawner.spawn(Box::new(move || {
        work(&|item: T| {
            let on_item = on_item.clone();
            inbox.send(Box::new(move |m, cx| on_item(m, cx, item)));
        });
    }));
}
